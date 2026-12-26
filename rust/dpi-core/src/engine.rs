//! The tunnel engine: a userspace TCP/IP stack (ipstack) on top of a TUN device that
//! terminates every app connection locally and re-originates it from a protected socket,
//! applying the desync strategy to the first payload.

use crate::bypass::DomainMatcher;
use crate::config::{EngineConfig, UdpFake};
use crate::desync;
use crate::doh::{DohClient, DohEndpoint};
use crate::net::{self, Protector};
use crate::resolver::Resolver;
use crate::stats::{ActiveGuard, Stats, StatsSnapshot};
use crate::{http, tls, udp};
use ipstack::{IpStack, IpStackConfig, IpStackStream, IpStackUdpStream, TcpConfig};
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::runtime::Handle;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

/// Shared state for all sessions.
pub struct Shared {
    pub config: EngineConfig,
    pub protector: Protector,
    pub stats: Arc<Stats>,
    pub resolver: Resolver,
    /// Compiled once from `config.bypass_domains`.
    pub bypass: DomainMatcher,
}

pub type Ctx = Arc<Shared>;

impl Shared {
    pub fn new(config: EngineConfig, protector: Protector) -> io::Result<Ctx> {
        let stats = Arc::new(Stats::default());
        let endpoint = DohEndpoint::from_config(&config.dns)?;
        let doh = DohClient::new(endpoint, protector.clone(), Duration::from_millis(config.dns.timeout_ms.max(1000)));
        let block_aaaa = config.dns.block_aaaa || config.block_ipv6;
        let resolver = Resolver::new(doh, block_aaaa, config.dns.cache_size, stats.clone());
        let bypass = DomainMatcher::new(&config.bypass_domains);
        Ok(Arc::new(Shared { config, protector, stats, resolver, bypass }))
    }
}

/// A running tunnel. Dropping it (or calling `stop`) tears everything down.
pub struct Engine {
    ctx: Ctx,
    task: JoinHandle<()>,
    running: Arc<AtomicBool>,
}

impl Engine {
    /// Starts the engine on `rt` over a packet `device` (one IP packet per read/write).
    pub fn start<D>(rt: &Handle, device: D, config: EngineConfig, protector: Protector) -> io::Result<Engine>
    where
        D: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let ctx = Shared::new(config, protector)?;
        let running = Arc::new(AtomicBool::new(true));
        let task = rt.spawn(run(ctx.clone(), device, running.clone()));
        Ok(Engine { ctx, task, running })
    }

    pub fn stats(&self) -> StatsSnapshot {
        self.ctx.stats.snapshot()
    }

    /// False once the TUN device was closed (e.g. VPN revoked by another app).
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed) && !self.task.is_finished()
    }

    pub fn stop(self) {
        // Drop does the work.
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        self.task.abort();
    }
}

async fn run<D>(ctx: Ctx, device: D, running: Arc<AtomicBool>)
where
    D: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut ip_cfg = IpStackConfig::default();
    ip_cfg.mtu_unchecked(ctx.config.mtu.max(1280));
    ip_cfg.packet_information(false);
    ip_cfg.udp_timeout(Duration::from_secs(ctx.config.udp_idle_timeout_s.max(5)));
    let mut tcp_cfg = TcpConfig::default();
    tcp_cfg.timeout = Duration::from_secs(ctx.config.tcp_idle_timeout_s.max(30));
    ip_cfg.with_tcp_config(tcp_cfg);

    let mut stack = IpStack::new(ip_cfg, device);
    // Sessions live in a JoinSet so that aborting the engine aborts every session too.
    let mut sessions: JoinSet<()> = JoinSet::new();
    log::info!("engine started: strategy={:?}", ctx.config.strategy.mode);

    loop {
        tokio::select! {
            accepted = stack.accept() => {
                let stream = match accepted {
                    Ok(s) => s,
                    Err(e) => {
                        log::info!("ip stack closed: {e}");
                        break;
                    }
                };
                dispatch(&ctx, &mut sessions, stream);
            }
            Some(_) = sessions.join_next(), if !sessions.is_empty() => {}
        }
    }
    running.store(false, Ordering::Relaxed);
}

fn dispatch(ctx: &Ctx, sessions: &mut JoinSet<()>, stream: IpStackStream) {
    match stream {
        IpStackStream::Tcp(tcp) => {
            let dst = tcp.peer_addr();
            if dst.is_ipv6() && ctx.config.block_ipv6 {
                Stats::inc(&ctx.stats.ipv6_blocked);
                drop(tcp); // reset → app falls back to IPv4 immediately
                return;
            }
            let ctx = ctx.clone();
            sessions.spawn(async move {
                if let Err(e) = handle_tcp(&ctx, tcp, dst).await {
                    log::debug!("tcp {dst}: {e}");
                }
            });
        }
        IpStackStream::Udp(flow) => {
            let dst = flow.peer_addr();
            if dst.port() == 53 {
                let ctx = ctx.clone();
                sessions.spawn(async move { handle_dns(&ctx, flow).await });
            } else if ctx.config.block_quic && dst.port() == 443 {
                Stats::inc(&ctx.stats.quic_blocked);
            } else if dst.is_ipv6() && ctx.config.block_ipv6 {
                Stats::inc(&ctx.stats.ipv6_blocked);
            } else {
                let ctx = ctx.clone();
                sessions.spawn(async move {
                    let fake = &ctx.config.udp_fake;
                    let fake = (fake.enabled && net::is_public(dst.ip())).then_some(fake);
                    if let Err(e) = handle_udp(&ctx, flow, dst, fake).await {
                        log::debug!("udp {dst}: {e}");
                    }
                });
            }
        }
        // ICMP and other protocols are not forwarded (ping does not work through the tunnel).
        IpStackStream::UnknownTransport(_) | IpStackStream::UnknownNetwork(_) => {}
    }
}

/// Whether more bytes are needed to see the whole first message (TLS record / HTTP head).
fn first_payload_complete(buf: &[u8]) -> bool {
    if buf.is_empty() {
        return false;
    }
    if buf[0] == tls::CONTENT_HANDSHAKE {
        return match tls::record_len(buf) {
            Some(total) => buf.len() >= total.min(tls::MAX_RECORD),
            None => buf.len() >= 5, // not a well-formed record: stop waiting
        };
    }
    if http::is_http_request(buf) {
        return http::headers_complete(buf) || buf.len() >= 8192;
    }
    true
}

/// Reads the client's first message. Returns an empty buffer for server-speaks-first protocols.
pub(crate) async fn read_first_payload<S: AsyncRead + Unpin>(client: &mut S, first_wait: Duration) -> io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = vec![0u8; 16 * 1024];
    let mut deadline = Instant::now() + first_wait;
    while !first_payload_complete(&buf) {
        match tokio::time::timeout_at(deadline, client.read(&mut tmp)).await {
            Err(_) => break,
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                if buf.is_empty() {
                    // Data started arriving: allow a little more time for the rest of the record.
                    deadline = Instant::now() + Duration::from_millis(250);
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            Ok(Err(e)) => return Err(e),
        }
    }
    Ok(buf)
}

/// Hostname the first payload is addressed to: TLS SNI, else HTTP Host.
fn first_host(first: &[u8]) -> Option<String> {
    if let Some(sni) = tls::parse_sni(first) {
        return Some(sni.host);
    }
    http::find_host(first).map(|h| h.host)
}

/// Counts bytes flowing through the upstream socket.
struct Counted<S> {
    inner: S,
    stats: Arc<Stats>,
}

impl<S: AsyncRead + Unpin> AsyncRead for Counted<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let r = Pin::new(&mut self.inner).poll_read(cx, buf);
        let n = buf.filled().len() - before;
        if n > 0 {
            Stats::add(&self.stats.bytes_down, n as u64);
        }
        r
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Counted<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let r = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = &r {
            Stats::add(&self.stats.bytes_up, *n as u64);
        }
        r
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Handles one app TCP connection to `dst`. Generic so it can be tested without a TUN.
pub async fn handle_tcp<S>(ctx: &Ctx, mut client: S, dst: SocketAddr) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let stats = ctx.stats.clone();
    let _guard = ActiveGuard::new(&stats.tcp_total, &stats.tcp_active);
    let cfg = &ctx.config;
    let connect = net::connect_tcp(dst, &*ctx.protector, Duration::from_millis(cfg.connect_timeout_ms));
    let first = read_first_payload(&mut client, Duration::from_millis(cfg.first_packet_timeout_ms));
    let (server, first) = tokio::join!(connect, first);
    let mut server = match server {
        Ok(s) => s,
        Err(e) => {
            Stats::inc(&stats.connect_failures);
            return Err(e);
        }
    };
    let first = first?;
    let bypass = !first.is_empty()
        && !ctx.bypass.is_empty()
        && first_host(&first).is_some_and(|h| ctx.bypass.matches(&h));
    if bypass {
        // Listed domain: forward the first message exactly as the app sent it.
        server.write_all(&first).await?;
        Stats::add(&stats.bytes_up, first.len() as u64);
        Stats::inc(&stats.bypassed);
    } else if !first.is_empty() {
        let plan = desync::send(&mut server, &cfg.strategy, &first).await?;
        Stats::add(&stats.bytes_up, first.len() as u64);
        if plan.fake_sent {
            Stats::inc(&stats.fake_sni_applied);
        }
        if plan.fake_sent || !plan.cuts.is_empty() || plan.data.len() != first.len() {
            Stats::inc(&stats.desync_applied);
            log::debug!("desync {:?} host={:?} cuts={:?}", plan.kind, plan.host, plan.cuts);
        }
    }
    let mut upstream = Counted { inner: server, stats: stats.clone() };
    match tokio::io::copy_bidirectional(&mut client, &mut upstream).await {
        Ok(_) => Ok(()),
        // Resets after data has flowed are normal connection teardown.
        Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe | io::ErrorKind::UnexpectedEof) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Answers DNS queries arriving on one UDP flow to port 53.
async fn handle_dns(ctx: &Ctx, mut udp: IpStackUdpStream) {
    let _guard = ActiveGuard::new(&ctx.stats.udp_total, &ctx.stats.udp_active);
    let mut buf = vec![0u8; 4096];
    loop {
        let n = match udp.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if let Some(resp) = ctx.resolver.answer(&buf[..n]).await {
            if udp.write_all(&resp).await.is_err() {
                break;
            }
        }
    }
}

/// Relays a generic UDP flow through a protected socket. With `fake`, decoys go out before the
/// first datagram the app sends. Generic so it can be tested without a TUN.
async fn handle_udp<S>(ctx: &Ctx, mut app: S, dst: SocketAddr, mut fake: Option<&UdpFake>) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let _guard = ActiveGuard::new(&ctx.stats.udp_total, &ctx.stats.udp_active);
    let sock = net::connect_udp(dst, &*ctx.protector).await?;
    let mut from_app = vec![0u8; 65536];
    let mut from_net = vec![0u8; 65536];
    loop {
        tokio::select! {
            r = app.read(&mut from_app) => {
                let n = r?; // TimedOut after the idle timeout ends the flow
                if n == 0 { break; }
                if let Some(f) = fake.take() {
                    let payload = udp::decoy_payload(ctx.config.strategy.fake_sni.as_deref());
                    if udp::send_decoys(&sock, f, &payload).await? > 0 {
                        Stats::inc(&ctx.stats.udp_desync_applied);
                    }
                }
                sock.send(&from_app[..n]).await?;
                Stats::add(&ctx.stats.bytes_up, n as u64);
            }
            r = sock.recv(&mut from_net) => {
                let n = r?;
                app.write_all(&from_net[..n]).await?;
                Stats::add(&ctx.stats.bytes_down, n as u64);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DesyncMode, PosSpec, Strategy};
    use crate::tls::tests::client_hello;

    #[test]
    fn completeness() {
        let ch = client_hello("a.example");
        assert!(!first_payload_complete(&ch[..10]));
        assert!(first_payload_complete(&ch));
        assert!(!first_payload_complete(b"GET / HTTP/1.1\r\nHost: a\r\n"));
        assert!(first_payload_complete(b"GET / HTTP/1.1\r\nHost: a\r\n\r\n"));
        assert!(first_payload_complete(b"SSH-2.0-x\r\n"));
        assert!(!first_payload_complete(b""));
    }

    /// Full session through `handle_tcp`: app ↔ engine (duplex) ↔ real TCP server.
    #[tokio::test]
    async fn relays_with_desync() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dst = listener.local_addr().unwrap();
        let ch = client_hello("discord.com");
        let expected = ch.clone();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut got = vec![0u8; expected.len()];
            s.read_exact(&mut got).await.unwrap();
            s.write_all(b"server-hello").await.unwrap();
            got
        });

        let mut config = EngineConfig::default();
        config.strategy = Strategy {
            mode: DesyncMode::Split,
            positions: vec![PosSpec::abs(1), "sni+1".parse().unwrap()],
            ..Default::default()
        };
        let ctx = Shared::new(config, Arc::new(net::NoProtect)).unwrap();
        let (mut app, engine_side) = tokio::io::duplex(64 * 1024);
        let ctx2 = ctx.clone();
        let session = tokio::spawn(async move { handle_tcp(&ctx2, engine_side, dst).await });

        // The app sends its ClientHello in two pieces, like a large PQ ClientHello over 2 segments.
        app.write_all(&ch[..100]).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        app.write_all(&ch[100..]).await.unwrap();
        let mut reply = [0u8; 12];
        app.read_exact(&mut reply).await.unwrap();
        assert_eq!(&reply, b"server-hello");
        assert_eq!(server.await.unwrap(), ch);
        drop(app);
        session.await.unwrap().unwrap();
        let s = ctx.stats.snapshot();
        assert_eq!((s.tcp_total, s.tcp_active, s.desync_applied), (1, 0, 1));
        assert!(s.bytes_up >= ch.len() as u64 && s.bytes_down >= 12);
    }

    /// Runs one session with a tlsrec+split strategy and returns (bytes the server got, stats).
    async fn session_bytes(sni: &str, bypass: &[&str]) -> (Vec<u8>, Vec<u8>, StatsSnapshot) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dst = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut got = Vec::new();
            s.read_to_end(&mut got).await.unwrap();
            got
        });
        let mut config = EngineConfig::default();
        config.strategy = Strategy {
            mode: DesyncMode::Split,
            positions: vec![PosSpec::abs(1)],
            tls_record_split: Some("sni".parse().unwrap()),
            ..Default::default()
        };
        config.bypass_domains = bypass.iter().map(|s| s.to_string()).collect();
        let ctx = Shared::new(config, Arc::new(net::NoProtect)).unwrap();
        let ch = client_hello(sni);
        let (mut app, engine_side) = tokio::io::duplex(64 * 1024);
        let ctx2 = ctx.clone();
        let session = tokio::spawn(async move { handle_tcp(&ctx2, engine_side, dst).await });
        app.write_all(&ch).await.unwrap();
        app.shutdown().await.unwrap();
        let got = server.await.unwrap();
        drop(app);
        session.await.unwrap().unwrap();
        (ch, got, ctx.stats.snapshot())
    }

    #[tokio::test]
    async fn bypassed_host_is_relayed_untouched() {
        let (ch, got, s) = session_bytes("www.turkiye.gov.tr", &["gov.tr", "google.com"]).await;
        assert_eq!(got, ch, "server must receive the ClientHello byte-for-byte");
        assert_eq!((s.bypassed, s.desync_applied), (1, 0));
    }

    #[tokio::test]
    async fn other_hosts_still_get_desync() {
        let (ch, got, s) = session_bytes("discord.com", &["gov.tr", "evildiscord.com"]).await;
        assert_ne!(got, ch, "tlsrec must have rewritten the record");
        assert_eq!((s.bypassed, s.desync_applied), (0, 1));
    }

    /// Sends two datagrams through `handle_udp`; returns what the server received, and the stats.
    async fn udp_session(fake: Option<UdpFake>, sni: Option<&str>) -> (Vec<Vec<u8>>, StatsSnapshot) {
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let dst = server.local_addr().unwrap();
        let mut config = EngineConfig::default();
        config.strategy.fake_sni = sni.map(String::from);
        let ctx = Shared::new(config, Arc::new(net::NoProtect)).unwrap();
        let (mut app, engine_side) = tokio::io::duplex(4096);
        let ctx2 = ctx.clone();
        let session = tokio::spawn(async move { handle_udp(&ctx2, engine_side, dst, fake.as_ref()).await });
        let mut got = Vec::new();
        let mut buf = [0u8; 2048];
        for msg in [b"first".as_slice(), b"second"] {
            app.write_all(msg).await.unwrap();
            loop {
                let (n, from) = tokio::time::timeout(Duration::from_secs(5), server.recv_from(&mut buf)).await.unwrap().unwrap();
                got.push(buf[..n].to_vec());
                if &buf[..n] == msg {
                    server.send_to(b"reply", from).await.unwrap();
                    break;
                }
            }
            let mut reply = [0u8; 5];
            app.read_exact(&mut reply).await.unwrap();
            assert_eq!(&reply, b"reply");
        }
        drop(app);
        session.await.unwrap().unwrap();
        (got, ctx.stats.snapshot())
    }

    #[tokio::test]
    async fn udp_decoys_precede_only_the_first_datagram() {
        let (got, s) = udp_session(Some(UdpFake { enabled: true, count: 3, ttl: 4 }), None).await;
        assert_eq!(got.len(), 5);
        assert!(got[..3].iter().all(|d| d == &vec![0u8; 64]));
        assert_eq!(got[3..], [b"first".to_vec(), b"second".to_vec()]);
        assert_eq!(s.udp_desync_applied, 1);
    }

    #[tokio::test]
    async fn udp_decoys_carry_the_fake_sni() {
        let (got, _) = udp_session(Some(UdpFake { enabled: true, count: 2, ttl: 4 }), Some("www.google.com")).await;
        assert_eq!(got.len(), 4);
        assert!(got[..2].iter().all(|d| d.len() == 1200 && d[1..5] == [0, 0, 0, 1]));
    }

    #[tokio::test]
    async fn udp_is_untouched_without_decoys() {
        let (got, s) = udp_session(None, Some("www.google.com")).await;
        assert_eq!(got, [b"first".to_vec(), b"second".to_vec()]);
        assert_eq!(s.udp_desync_applied, 0);
    }

    /// Server-speaks-first protocols must not be blocked by the first-payload wait.
    #[tokio::test]
    async fn server_first_protocol() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dst = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(b"220 ready\r\n").await.unwrap();
            let mut b = [0u8; 4];
            s.read_exact(&mut b).await.unwrap();
            s.write_all(&b).await.unwrap();
        });
        let mut config = EngineConfig::default();
        config.first_packet_timeout_ms = 100;
        let ctx = Shared::new(config, Arc::new(net::NoProtect)).unwrap();
        let (mut app, engine_side) = tokio::io::duplex(4096);
        tokio::spawn(async move { handle_tcp(&ctx, engine_side, dst).await });
        let mut banner = [0u8; 11];
        app.read_exact(&mut banner).await.unwrap();
        assert_eq!(&banner, b"220 ready\r\n");
        app.write_all(b"PING").await.unwrap();
        let mut echo = [0u8; 4];
        app.read_exact(&mut echo).await.unwrap();
        assert_eq!(&echo, b"PING");
    }
}
