//! DNS-over-HTTPS client (RFC 8484, POST application/dns-message) on top of rustls and a
//! small HTTP/1.1 keep-alive connection pool. No hyper/reqwest: keeps the .so small.

use crate::config::DnsConfig;
use crate::net::{self, Protector};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

const MAX_IDLE: usize = 4;
const MAX_RESPONSE: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DohEndpoint {
    pub host: String,
    pub port: u16,
    pub path: String,
    pub bootstrap: Vec<IpAddr>,
}

fn ips(list: &[&str]) -> Vec<IpAddr> {
    list.iter().filter_map(|s| s.parse().ok()).collect()
}

/// Parses `https://host[:port]/path`.
pub fn parse_url(url: &str) -> io::Result<(String, u16, String)> {
    let bad = || io::Error::new(io::ErrorKind::InvalidInput, format!("invalid DoH URL '{url}'"));
    let rest = url.trim().strip_prefix("https://").ok_or_else(bad)?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/dns-query"),
    };
    if authority.is_empty() {
        return Err(bad());
    }
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let end = v6.find(']').ok_or_else(bad)?;
        let port = v6[end + 1..].strip_prefix(':').map(|p| p.parse::<u16>()).transpose().map_err(|_| bad())?;
        (v6[..end].to_string(), port.unwrap_or(443))
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h.to_string(), p.parse::<u16>().map_err(|_| bad())?)
    } else {
        (authority.to_string(), 443)
    };
    Ok((host, port, path.to_string()))
}

impl DohEndpoint {
    pub fn from_config(cfg: &DnsConfig) -> io::Result<Self> {
        let (host, path, boot): (&str, &str, Vec<IpAddr>) = match cfg.provider.to_ascii_lowercase().as_str() {
            "cloudflare" => ("cloudflare-dns.com", "/dns-query", ips(&["1.1.1.1", "1.0.0.1", "2606:4700:4700::1111"])),
            "google" => ("dns.google", "/dns-query", ips(&["8.8.8.8", "8.8.4.4", "2001:4860:4860::8888"])),
            "quad9" => ("dns.quad9.net", "/dns-query", ips(&["9.9.9.9", "149.112.112.112", "2620:fe::fe"])),
            "adguard" => ("dns.adguard-dns.com", "/dns-query", ips(&["94.140.14.14", "94.140.15.15"])),
            "custom" => {
                let url = cfg
                    .custom_url
                    .as_deref()
                    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "custom DoH provider without URL"))?;
                let (host, port, path) = parse_url(url)?;
                let mut bootstrap: Vec<IpAddr> = cfg.bootstrap.iter().filter_map(|s| s.parse().ok()).collect();
                if let Ok(ip) = host.parse::<IpAddr>() {
                    bootstrap.insert(0, ip);
                }
                return Ok(DohEndpoint { host, port, path, bootstrap });
            }
            other => return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("unknown DoH provider '{other}'"))),
        };
        Ok(DohEndpoint { host: host.into(), port: 443, path: path.into(), bootstrap: boot })
    }
}

/// ring provider (small, builds everywhere). Post-quantum key exchange would need aws-lc-rs.
#[allow(deprecated)]
pub(crate) fn crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

pub(crate) fn tls_config() -> Arc<rustls::ClientConfig> {
    let provider = crypto_provider();
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring supports default protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(cfg)
}

type Conn = TlsStream<TcpStream>;

pub struct DohClient {
    endpoint: DohEndpoint,
    connector: TlsConnector,
    protector: Protector,
    pool: Mutex<Vec<Conn>>,
    timeout: Duration,
}

impl DohClient {
    pub fn new(endpoint: DohEndpoint, protector: Protector, timeout: Duration) -> Self {
        DohClient { endpoint, connector: TlsConnector::from(tls_config()), protector, pool: Mutex::new(Vec::new()), timeout }
    }

    pub fn endpoint(&self) -> &DohEndpoint {
        &self.endpoint
    }

    async fn addresses(&self) -> io::Result<Vec<SocketAddr>> {
        let port = self.endpoint.port;
        if !self.endpoint.bootstrap.is_empty() {
            // Prefer IPv4 first: more reliable on mobile carriers.
            let mut v: Vec<SocketAddr> = self.endpoint.bootstrap.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
            v.sort_by_key(|a| a.is_ipv6());
            return Ok(v);
        }
        // Custom host without bootstrap: the app is excluded from the VPN, so system DNS works.
        let found: Vec<SocketAddr> = tokio::net::lookup_host((self.endpoint.host.as_str(), port)).await?.collect();
        if found.is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "DoH host did not resolve"));
        }
        Ok(found)
    }

    async fn connect(&self) -> io::Result<Conn> {
        let mut last = io::Error::other("no DoH address");
        for addr in self.addresses().await? {
            match net::connect_tcp(addr, &*self.protector, self.timeout).await {
                Ok(tcp) => {
                    let name = rustls::pki_types::ServerName::try_from(self.endpoint.host.clone())
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
                    return self.connector.connect(name, tcp).await;
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn take_idle(&self) -> Option<Conn> {
        self.pool.lock().ok()?.pop()
    }

    fn put_idle(&self, c: Conn) {
        if let Ok(mut p) = self.pool.lock() {
            if p.len() < MAX_IDLE {
                p.push(c);
            }
        }
    }

    /// Sends a wire-format DNS query and returns the wire-format response.
    pub async fn exchange(&self, query: &[u8]) -> io::Result<Vec<u8>> {
        let fut = async {
            if let Some(conn) = self.take_idle() {
                // A pooled connection may have been closed by the server: retry once on a new one.
                if let Ok(r) = self.exchange_on(conn, query).await {
                    return Ok(r);
                }
            }
            let conn = self.connect().await?;
            self.exchange_on(conn, query).await
        };
        tokio::time::timeout(self.timeout, fut)
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "DoH timeout"))?
    }

    async fn exchange_on(&self, mut conn: Conn, query: &[u8]) -> io::Result<Vec<u8>> {
        let ep = &self.endpoint;
        let host_hdr = if ep.port == 443 { ep.host.clone() } else { format!("{}:{}", ep.host, ep.port) };
        let mut req = format!(
            "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/dns-message\r\nAccept: application/dns-message\r\nContent-Length: {}\r\n\r\n",
            ep.path,
            host_hdr,
            query.len()
        )
        .into_bytes();
        req.extend_from_slice(query);
        conn.write_all(&req).await?;
        conn.flush().await?;
        let resp = read_http_response(&mut conn).await?;
        if resp.status != 200 {
            return Err(io::Error::other(format!("DoH HTTP status {}", resp.status)));
        }
        if resp.keep_alive {
            self.put_idle(conn);
        }
        Ok(resp.body)
    }
}

pub(crate) struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub keep_alive: bool,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Reads one HTTP/1.1 response (Content-Length or chunked).
pub(crate) async fn read_http_response<R: AsyncReadExt + Unpin>(r: &mut R) -> io::Result<HttpResponse> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > MAX_RESPONSE {
            return Err(io::Error::other("HTTP header too large"));
        }
        let n = r.read(&mut tmp).await?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status: u16 = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| io::Error::other("bad status line"))?;
    let mut content_len: Option<usize> = None;
    let mut chunked = false;
    let mut keep_alive = !status_line.starts_with("HTTP/1.0");
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            let v = v.trim();
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => content_len = v.parse().ok(),
                "transfer-encoding" => chunked = v.to_ascii_lowercase().contains("chunked"),
                "connection" => keep_alive = !v.eq_ignore_ascii_case("close"),
                _ => {}
            }
        }
    }
    let mut rest = buf[head_end..].to_vec();
    let body = if chunked {
        let mut body = Vec::new();
        loop {
            let line_end = loop {
                if let Some(i) = find(&rest, b"\r\n") {
                    break i;
                }
                let n = r.read(&mut tmp).await?;
                if n == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "chunk"));
                }
                rest.extend_from_slice(&tmp[..n]);
            };
            let size_str = String::from_utf8_lossy(&rest[..line_end]).to_string();
            let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("").trim(), 16).map_err(|_| io::Error::other("bad chunk size"))?;
            rest.drain(..line_end + 2);
            if size == 0 {
                break;
            }
            while rest.len() < size + 2 {
                let n = r.read(&mut tmp).await?;
                if n == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "chunk body"));
                }
                rest.extend_from_slice(&tmp[..n]);
            }
            body.extend_from_slice(&rest[..size]);
            rest.drain(..size + 2);
            if body.len() > MAX_RESPONSE {
                return Err(io::Error::other("HTTP body too large"));
            }
        }
        body
    } else {
        let len = content_len.ok_or_else(|| io::Error::other("missing Content-Length"))?;
        if len > MAX_RESPONSE {
            return Err(io::Error::other("HTTP body too large"));
        }
        while rest.len() < len {
            let n = r.read(&mut tmp).await?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "body"));
            }
            rest.extend_from_slice(&tmp[..n]);
        }
        rest.truncate(len);
        rest
    };
    Ok(HttpResponse { status, body, keep_alive })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_parsing() {
        assert_eq!(parse_url("https://dns.example/dns-query").unwrap(), ("dns.example".into(), 443, "/dns-query".into()));
        assert_eq!(parse_url("https://dns.example:8443/q?x=1").unwrap(), ("dns.example".into(), 8443, "/q?x=1".into()));
        assert_eq!(parse_url("https://[2606:4700::1111]/dns-query").unwrap().0, "2606:4700::1111");
        assert_eq!(parse_url("https://host").unwrap().2, "/dns-query");
        assert!(parse_url("http://plain/dns").is_err());
    }

    #[test]
    fn providers() {
        let mut c = DnsConfig::default();
        assert_eq!(DohEndpoint::from_config(&c).unwrap().host, "cloudflare-dns.com");
        c.provider = "quad9".into();
        assert_eq!(DohEndpoint::from_config(&c).unwrap().bootstrap[0].to_string(), "9.9.9.9");
        c.provider = "custom".into();
        c.custom_url = Some("https://doh.example.net/q".into());
        c.bootstrap = vec!["10.0.0.53".into()];
        let ep = DohEndpoint::from_config(&c).unwrap();
        assert_eq!((ep.host.as_str(), ep.path.as_str(), ep.bootstrap.len()), ("doh.example.net", "/q", 1));
        c.provider = "nope".into();
        assert!(DohEndpoint::from_config(&c).is_err());
    }

    #[tokio::test]
    async fn http_parsing() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: application/dns-message\r\nContent-Length: 3\r\n\r\nabc".to_vec();
        let r = read_http_response(&mut &raw[..]).await.unwrap();
        assert_eq!((r.status, r.body.as_slice(), r.keep_alive), (200, &b"abc"[..], true));
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n2\r\nab\r\n1\r\nc\r\n0\r\n\r\n".to_vec();
        let r = read_http_response(&mut &raw[..]).await.unwrap();
        assert_eq!((r.body.as_slice(), r.keep_alive), (&b"abc"[..], false));
    }

    /// Real network round-trip. Run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_cloudflare() {
        let ep = DohEndpoint::from_config(&DnsConfig::default()).unwrap();
        let c = DohClient::new(ep, Arc::new(net::NoProtect), Duration::from_secs(5));
        let resp = c.exchange(&crate::dns::build_query(0, "example.com", crate::dns::TYPE_A)).await.unwrap();
        assert!(!crate::dns::addresses(&resp).is_empty());
        // Second query reuses the pooled connection.
        let resp = c.exchange(&crate::dns::build_query(0, "discord.com", crate::dns::TYPE_A)).await.unwrap();
        assert!(!crate::dns::addresses(&resp).is_empty());
    }
}
