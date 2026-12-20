//! Strategy prober: resolves targets via DoH (immune to DNS poisoning), connects directly and
//! performs a full, certificate-verified TLS handshake whose ClientHello is sent through the
//! desync engine. A strategy "works" for a host when the handshake completes.

use crate::config::{DnsConfig, Strategy};
use crate::desync;
use crate::doh::{tls_config, DohClient, DohEndpoint};
use crate::net::{self, Protector};
use crate::resolver::Resolver;
use crate::stats::Stats;
use serde::Serialize;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::task::JoinSet;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TargetResult {
    pub host: String,
    pub ok: bool,
    /// Connect + TLS handshake time.
    pub latency_ms: u64,
    pub ip: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ProbeReport {
    pub results: Vec<TargetResult>,
    pub success: usize,
    pub total: usize,
    /// Average latency of successful targets (0 when none succeeded).
    pub avg_latency_ms: u64,
}

impl ProbeReport {
    fn from_results(mut results: Vec<TargetResult>) -> Self {
        results.sort_by(|a, b| a.host.cmp(&b.host));
        let ok: Vec<&TargetResult> = results.iter().filter(|r| r.ok).collect();
        let avg = if ok.is_empty() { 0 } else { ok.iter().map(|r| r.latency_ms).sum::<u64>() / ok.len() as u64 };
        ProbeReport { success: ok.len(), total: results.len(), avg_latency_ms: avg, results }
    }
}

/// Reusable prober (keeps the DoH resolver warm across strategies).
pub struct Prober {
    resolver: Resolver,
    protector: Protector,
    tls: Arc<rustls::ClientConfig>,
}

impl Prober {
    pub fn new(dns: &DnsConfig, protector: Protector) -> io::Result<Self> {
        let ep = DohEndpoint::from_config(dns)?;
        let doh = DohClient::new(ep, protector.clone(), Duration::from_millis(dns.timeout_ms.max(1000)));
        let mut tls = (*tls_config()).clone();
        tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(Prober {
            resolver: Resolver::new(doh, false, 256, Arc::new(Stats::default())),
            protector,
            tls: Arc::new(tls),
        })
    }

    async fn resolve(&self, host: &str) -> io::Result<IpAddr> {
        if let Ok(ip) = host.parse::<IpAddr>() {
            return Ok(ip);
        }
        let addrs = self.resolver.lookup(host).await;
        addrs
            .iter()
            .find(|a| a.is_ipv4())
            .or_else(|| addrs.first())
            .copied()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "DoH lookup failed"))
    }

    /// Tests `strategy` against all `hosts` concurrently (port 443).
    pub async fn probe(self: &Arc<Self>, strategy: &Strategy, hosts: &[String], timeout: Duration) -> ProbeReport {
        let mut set = JoinSet::new();
        for host in hosts {
            let me = self.clone();
            let host = host.clone();
            let strategy = strategy.clone();
            set.spawn(async move {
                let started = Instant::now();
                let ip = me.resolve(&host).await;
                let res = match ip {
                    Ok(ip) => {
                        let t = Instant::now();
                        match tokio::time::timeout(timeout, me.handshake(&strategy, &host, SocketAddr::new(ip, 443))).await {
                            Ok(Ok(())) => Ok((ip, t.elapsed())),
                            Ok(Err(e)) => Err((Some(ip), e.to_string())),
                            Err(_) => Err((Some(ip), "timeout".to_string())),
                        }
                    }
                    Err(e) => Err((None, e.to_string())),
                };
                match res {
                    Ok((ip, d)) => TargetResult { host, ok: true, latency_ms: d.as_millis() as u64, ip: Some(ip.to_string()), error: None },
                    Err((ip, e)) => TargetResult {
                        host,
                        ok: false,
                        latency_ms: started.elapsed().as_millis() as u64,
                        ip: ip.map(|i| i.to_string()),
                        error: Some(e),
                    },
                }
            });
        }
        let mut results = Vec::with_capacity(hosts.len());
        while let Some(r) = set.join_next().await {
            if let Ok(r) = r {
                results.push(r);
            }
        }
        ProbeReport::from_results(results)
    }

    async fn handshake(&self, strategy: &Strategy, host: &str, addr: SocketAddr) -> io::Result<()> {
        let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut conn = rustls::ClientConnection::new(self.tls.clone(), name).map_err(io::Error::other)?;
        let mut tcp = net::connect_tcp(addr, &*self.protector, Duration::from_secs(5)).await?;

        // First flight = ClientHello, sent through the desync engine.
        let mut hello = Vec::new();
        conn.write_tls(&mut hello)?;
        desync::send(&mut tcp, strategy, &hello).await?;

        let mut buf = vec![0u8; 16 * 1024];
        while conn.is_handshaking() {
            while conn.wants_write() {
                let mut out = Vec::new();
                conn.write_tls(&mut out)?;
                tcp.write_all(&out).await?;
            }
            if !conn.is_handshaking() {
                break;
            }
            let n = tcp.read(&mut buf).await?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "connection closed during handshake (likely DPI)"));
            }
            let mut rd = &buf[..n];
            while !rd.is_empty() {
                conn.read_tls(&mut rd)?;
                conn.process_new_packets().map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            }
        }
        // Flush the client Finished so the server sees a clean handshake.
        while conn.wants_write() {
            let mut out = Vec::new();
            conn.write_tls(&mut out)?;
            tcp.write_all(&out).await?;
        }
        conn.send_close_notify();
        let mut out = Vec::new();
        let _ = conn.write_tls(&mut out);
        let _ = tcp.write_all(&out).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DesyncMode, PosSpec};

    #[test]
    fn report_aggregation() {
        let r = |h: &str, ok, ms| TargetResult { host: h.into(), ok, latency_ms: ms, ip: None, error: None };
        let rep = ProbeReport::from_results(vec![r("b", true, 100), r("a", false, 5000), r("c", true, 50)]);
        assert_eq!((rep.success, rep.total, rep.avg_latency_ms), (2, 3, 75));
        assert_eq!(rep.results[0].host, "a");
    }

    /// Real network probe. Run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_probe() {
        let p = Arc::new(Prober::new(&DnsConfig::default(), Arc::new(net::NoProtect)).unwrap());
        let s = Strategy { mode: DesyncMode::Split, positions: vec![PosSpec::abs(1), "sni+1".parse().unwrap()], ..Default::default() };
        let rep = p.probe(&s, &["www.google.com".to_string(), "example.com".to_string()], Duration::from_secs(8)).await;
        println!("{}", serde_json::to_string_pretty(&rep).unwrap());
        assert_eq!(rep.success, 2);
    }
}
