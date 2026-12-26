//! Test client for `scripts/test-fake-sni.sh`: sends a real ClientHello through the fake-SNI path
//! to an echo server and checks that the server received exactly the real bytes.
//!
//! Usage: fake_sni_client <server ip:port> <decoy ttl>

use dpi_core::{desync, fake, net, DesyncMode, NoProtect, Strategy};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let server = args[1].parse().expect("ip:port");
    let fake_ttl = args[2].parse().expect("ttl");
    for mode in [DesyncMode::None, DesyncMode::Split, DesyncMode::Disorder] {
        for len in [300, 517, 1900, 4000] {
            for tlsrec in [false, true] {
                let hello = fake::client_hello("blocked.example", len).unwrap();
                let strategy = Strategy {
                    mode,
                    positions: vec!["1".parse().unwrap(), "sni+2".parse().unwrap()],
                    tls_record_split: tlsrec.then(|| "sni".parse().unwrap()),
                    fake_sni: Some("decoy.example".into()),
                    fake_ttl,
                    ..Default::default()
                };
                let mut stream = net::connect_tcp(server, &NoProtect, Duration::from_secs(5)).await.expect("connect");
                let start = Instant::now();
                let plan = desync::send(&mut stream, &strategy, &hello).await.expect("send");
                assert!(plan.fake_sent, "the decoy was not sent");
                let mut echo = vec![0u8; plan.data.len()];
                tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut echo)).await.expect("echo timed out").expect("echo");
                assert!(echo == plan.data, "server received altered data: {mode:?} len={len} tlsrec={tlsrec}");
                println!("ok {mode:?} len={len} tlsrec={tlsrec} {} ms", start.elapsed().as_millis());
            }
        }
    }
}
