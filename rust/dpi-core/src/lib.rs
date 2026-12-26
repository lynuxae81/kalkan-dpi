//! # dpi-core
//!
//! Platform independent DPI-bypass engine. It contains no Android or iOS specific code:
//! platforms hand it a packet device (TUN fd) and a [`net::SocketProtector`], and drive it
//! through [`engine::Engine`] and [`probe::Prober`].
//!
//! * [`tls`] / [`http`] — ClientHello SNI and HTTP Host inspection
//! * [`bypass`] — domains relayed without desync
//! * [`desync`] — split / disorder / OOB / TLS record splitting / Host tricks
//! * [`fake`] — decoy ClientHello with a chosen SNI
//! * [`udp`] — optional low-TTL decoys for UDP flows
//! * [`doh`] / [`resolver`] — encrypted DNS with caching and AAAA suppression
//! * [`engine`] — userspace TCP/IP stack and session router
//! * [`probe`] — automatic strategy finder backend

pub mod bypass;
pub mod config;
pub mod desync;
#[cfg(unix)]
pub mod device;
pub mod dns;
pub mod doh;
pub mod engine;
pub mod fake;
pub mod http;
pub mod net;
pub mod probe;
pub mod resolver;
pub mod stats;
pub mod tls;
pub mod udp;

pub use config::{DesyncMode, DnsConfig, EngineConfig, HttpTricks, PosSpec, Strategy, UdpFake};
pub use engine::Engine;
pub use net::{NoProtect, SocketProtector};
pub use probe::{ProbeReport, Prober};
pub use stats::StatsSnapshot;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
