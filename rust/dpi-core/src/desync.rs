//! The desync engine: turns a strategy + first payload into a sequence of socket writes.

use crate::config::{DesyncMode, Strategy};
use crate::{bypass, fake, http, net, tls};
use socket2::SockRef;
use std::io;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

/// What kind of first payload was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadKind {
    Tls,
    Http,
    Other,
}

/// Result of planning: final bytes and the cut offsets (strictly increasing, inside the data).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub data: Vec<u8>,
    pub cuts: Vec<usize>,
    pub kind: PayloadKind,
    pub host: Option<String>,
    /// Set by [`send`] when a fake-SNI decoy went out first.
    pub fake_sent: bool,
}

impl Plan {
    /// The segments that will be written, in logical order.
    pub fn segments(&self) -> Vec<&[u8]> {
        let mut out = Vec::with_capacity(self.cuts.len() + 1);
        let mut prev = 0;
        for &c in &self.cuts {
            out.push(&self.data[prev..c]);
            prev = c;
        }
        out.push(&self.data[prev..]);
        out
    }
}

/// Plans how `payload` is sent under `strategy`. Pure function (unit-testable, no I/O).
pub fn plan(strategy: &Strategy, payload: &[u8]) -> Plan {
    let (kind, host) = if tls::is_tls_handshake(payload) {
        let sni = tls::parse_sni(payload);
        (PayloadKind::Tls, sni.map(|s| (s.offset, s.len, s.host)))
    } else if http::is_http_request(payload) {
        let h = http::find_host(payload);
        (PayloadKind::Http, h.map(|h| (h.value_offset, h.value_len, h.host)))
    } else {
        (PayloadKind::Other, None)
    };
    let host_span = host.as_ref().map(|(o, l, _)| (*o, *l));
    let host_name = host.map(|(_, _, h)| h);

    let enabled = match kind {
        PayloadKind::Tls => strategy.apply_tls,
        PayloadKind::Http => strategy.apply_http,
        PayloadKind::Other => false,
    };
    if !enabled {
        return Plan { data: payload.to_vec(), cuts: vec![], kind, host: host_name, fake_sent: false };
    }

    // Cut points on the original payload.
    let mut cuts: Vec<usize> = if strategy.mode == DesyncMode::None {
        vec![]
    } else {
        strategy.positions.iter().filter_map(|p| p.resolve(payload.len(), host_span)).collect()
    };

    let mut data = payload.to_vec();
    match kind {
        PayloadKind::Tls => {
            if let Some(at) = strategy.tls_record_split.and_then(|p| p.resolve(payload.len(), host_span)) {
                if let Some(split) = tls::split_record(payload, at) {
                    data = split;
                    // A new 5-byte record header was inserted at `at`.
                    for c in cuts.iter_mut() {
                        if *c >= at {
                            *c += 5;
                        }
                    }
                }
            }
        }
        PayloadKind::Http => {
            if strategy.http.any() {
                let before = data.len();
                data = http::apply_tricks(&data, &strategy.http);
                if data.len() != before {
                    // remove_space shortened the header: recompute cuts on the new payload.
                    let span = http::find_host(&data).map(|h| (h.value_offset, h.value_len));
                    cuts = if strategy.mode == DesyncMode::None {
                        vec![]
                    } else {
                        strategy.positions.iter().filter_map(|p| p.resolve(data.len(), span)).collect()
                    };
                }
            }
        }
        PayloadKind::Other => {}
    }

    cuts.retain(|&c| c > 0 && c < data.len());
    cuts.sort_unstable();
    cuts.dedup();
    Plan { data, cuts, kind, host: host_name, fake_sent: false }
}

fn get_ttl(stream: &TcpStream, v6: bool) -> io::Result<u32> {
    if v6 {
        SockRef::from(stream).unicast_hops_v6()
    } else {
        stream.ttl()
    }
}

fn set_ttl(stream: &TcpStream, v6: bool, ttl: u32) -> io::Result<()> {
    if v6 {
        SockRef::from(stream).set_unicast_hops_v6(ttl)
    } else {
        stream.set_ttl(ttl)
    }
}

async fn pause(ms: u64) {
    if ms > 0 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    } else {
        tokio::task::yield_now().await;
    }
}

/// The decoy ClientHello for this payload, or `None` when fake SNI is off or does not apply.
fn decoy_for(strategy: &Strategy, plan: &Plan, peer: std::net::IpAddr) -> Option<Vec<u8>> {
    if plan.kind != PayloadKind::Tls || !strategy.apply_tls || plan.host.is_none() || !net::is_public(peer) {
        return None;
    }
    let host = bypass::normalize(strategy.fake_sni.as_deref()?)?;
    fake::client_hello(&host, plan.data.len())
}

/// Sends everything but the last byte with the content of `decoy` and a low TTL, then puts the real
/// bytes in its place for the kernel to retransmit. The last byte, sent normally by the caller,
/// makes the server report the gap at once. The segments follow `plan.cuts`; the low TTL takes the
/// place of disorder, and OOB is not used.
/// Returns how many bytes are queued; 0 means that nothing was sent.
#[cfg(any(target_os = "linux", target_os = "android"))]
async fn send_decoy(stream: &TcpStream, strategy: &Strategy, plan: &Plan, decoy: &[u8]) -> io::Result<usize> {
    let end = plan.data.len() - 1;
    if !fake::supported() {
        return Ok(0);
    }
    let file = match fake::SwapFile::new(&decoy[..end]) {
        Ok(f) => f,
        Err(e) => {
            log::warn!("fake SNI unavailable: {e}");
            return Ok(0);
        }
    };
    let v6 = stream.peer_addr()?.is_ipv6();
    let orig = get_ttl(stream, v6)?;
    set_ttl(stream, v6, strategy.fake_ttl.max(1) as u32)?;
    let mut sent = 0;
    for to in plan.cuts.iter().copied().filter(|&c| c < end).chain([end]) {
        sent += file.send(stream, sent, to);
        if sent < to {
            break;
        }
    }
    if sent > 0 {
        // Let the decoy leave the device before its bytes change.
        pause(strategy.delay_ms.max(5)).await;
        // Must come before the TTL is restored, or a retransmitted decoy could reach the server.
        file.replace(&plan.data[..end])?;
    }
    set_ttl(stream, v6, orig)?;
    Ok(sent)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
async fn send_decoy(_: &TcpStream, _: &Strategy, _: &Plan, _: &[u8]) -> io::Result<usize> {
    Ok(0)
}

/// Sends `payload` over a connected, TCP_NODELAY stream applying `strategy`.
/// Returns the plan that was executed (useful for logging/stats).
pub async fn send(stream: &mut TcpStream, strategy: &Strategy, payload: &[u8]) -> io::Result<Plan> {
    let mut plan = plan(strategy, payload);
    if let Some(decoy) = decoy_for(strategy, &plan, stream.peer_addr()?.ip()) {
        let sent = send_decoy(stream, strategy, &plan, &decoy).await?;
        if sent > 0 {
            stream.write_all(&plan.data[sent..]).await?;
            plan.fake_sent = true;
            return Ok(plan);
        }
    }
    if plan.cuts.is_empty() || strategy.mode == DesyncMode::None {
        stream.write_all(&plan.data).await?;
        return Ok(plan);
    }
    let v6 = stream.peer_addr()?.is_ipv6();
    let disorder = matches!(strategy.mode, DesyncMode::Disorder | DesyncMode::Disoob);
    let oob = matches!(strategy.mode, DesyncMode::Oob | DesyncMode::Disoob);
    let segments = plan.segments();

    for (i, seg) in segments.iter().enumerate() {
        if i == 0 && disorder {
            let orig = get_ttl(stream, v6)?;
            set_ttl(stream, v6, strategy.disorder_ttl.max(1) as u32)?;
            let res = stream.write_all(seg).await;
            // Give the kernel a moment to put the low-TTL segment on the wire before restoring.
            pause(strategy.delay_ms.max(1)).await;
            set_ttl(stream, v6, orig)?;
            res?;
        } else {
            stream.write_all(seg).await?;
        }
        if i == 0 && oob {
            // Urgent byte: ignored by the server's TCP stack, confuses stream reassembly in DPI.
            let _ = SockRef::from(&*stream).send_out_of_band(&[strategy.oob_byte]);
        }
        if i + 1 < segments.len() {
            pause(strategy.delay_ms).await;
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{HttpTricks, PosSpec};
    use crate::tls::tests::client_hello;

    fn strat(mode: DesyncMode, pos: &[&str]) -> Strategy {
        Strategy { mode, positions: pos.iter().map(|p| p.parse::<PosSpec>().unwrap()).collect(), ..Default::default() }
    }

    #[test]
    fn split_at_sni() {
        let ch = client_hello("discord.com");
        let sni = tls::parse_sni(&ch).unwrap();
        let p = plan(&strat(DesyncMode::Split, &["1", "sni+2"]), &ch);
        assert_eq!(p.kind, PayloadKind::Tls);
        assert_eq!(p.host.as_deref(), Some("discord.com"));
        assert_eq!(p.cuts, vec![1, sni.offset + 2]);
        assert_eq!(p.segments().concat(), ch);
    }

    #[test]
    fn tlsrec_shifts_cuts() {
        let ch = client_hello("discord.com");
        let sni = tls::parse_sni(&ch).unwrap();
        let mut s = strat(DesyncMode::Disorder, &["1", "sni+4"]);
        s.tls_record_split = Some("sni".parse().unwrap());
        let p = plan(&s, &ch);
        assert_eq!(p.data.len(), ch.len() + 5);
        assert_eq!(p.cuts, vec![1, sni.offset + 4 + 5]);
        // The byte after the second cut must be the same hostname byte as in the original.
        assert_eq!(p.data[p.cuts[1]], ch[sni.offset + 4]);
    }

    #[test]
    fn http_tricks_and_cuts() {
        let req = b"GET / HTTP/1.1\r\nHost: blocked.example\r\n\r\n";
        let mut s = strat(DesyncMode::Split, &["host+1"]);
        s.http = HttpTricks { remove_space: true, ..Default::default() };
        let p = plan(&s, req);
        assert_eq!(p.kind, PayloadKind::Http);
        let text = String::from_utf8(p.data.clone()).unwrap();
        assert!(text.contains("Host:blocked.example"));
        assert_eq!(&p.data[p.cuts[0] - 1..p.cuts[0] + 1], b"bl");
    }

    #[test]
    fn unknown_payload_untouched() {
        let p = plan(&strat(DesyncMode::Disorder, &["1"]), b"SSH-2.0-OpenSSH\r\n");
        assert_eq!(p.kind, PayloadKind::Other);
        assert!(p.cuts.is_empty());
    }

    #[test]
    fn decoy_only_for_tls_to_public_hosts() {
        let public = "1.1.1.1".parse().unwrap();
        let mut s = strat(DesyncMode::Split, &["1"]);
        let hello = plan(&s, &client_hello("discord.com"));
        assert!(decoy_for(&s, &hello, public).is_none(), "off by default");
        s.fake_sni = Some("WWW.google.com.".into());
        let decoy = decoy_for(&s, &hello, public).unwrap();
        assert_eq!(decoy.len(), hello.data.len());
        assert_eq!(tls::parse_sni(&decoy).unwrap().host, "www.google.com");
        assert!(decoy_for(&s, &hello, "192.168.1.5".parse().unwrap()).is_none());
        let http = plan(&s, b"GET / HTTP/1.1\r\nHost: a.example\r\n\r\n");
        assert!(decoy_for(&s, &http, public).is_none());
        s.fake_sni = Some("not a host".into());
        assert!(decoy_for(&s, &hello, public).is_none());
    }

    /// End-to-end over loopback: every mode must deliver the exact bytes to the server.
    #[tokio::test]
    async fn modes_deliver_payload_intact() {
        use tokio::io::AsyncReadExt;
        for mode in [DesyncMode::None, DesyncMode::Split, DesyncMode::Disorder] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let ch = client_hello("discord.com");
            let expected = ch.clone();
            let server = tokio::spawn(async move {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut got = vec![0u8; expected.len()];
                s.read_exact(&mut got).await.unwrap();
                got
            });
            let mut c = crate::net::connect_tcp(addr, &crate::net::NoProtect, Duration::from_secs(2)).await.unwrap();
            let s = strat(mode, &["1", "sni+1"]);
            send(&mut c, &s, &ch).await.unwrap();
            let got = server.await.unwrap();
            assert_eq!(got, ch, "mode {mode:?}");
        }
    }
}
