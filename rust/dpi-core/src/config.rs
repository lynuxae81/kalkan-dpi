//! Engine and strategy configuration. Everything is (de)serialisable from JSON so that
//! the Android/iOS layers and `assets/strategies.json` share exactly one schema.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// How the first payload of a connection is fragmented on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DesyncMode {
    /// Send unchanged (TLS record / HTTP tricks may still apply).
    #[default]
    None,
    /// Cut the payload into separate TCP segments.
    Split,
    /// Like split, but the first segment is sent with a low TTL so it dies before the DPI box
    /// and is later retransmitted by the kernel: the server receives segments out of order.
    Disorder,
    /// Split, plus one TCP urgent (out-of-band) byte after the first segment.
    Oob,
    /// Disorder + OOB.
    Disoob,
}

/// Reference point inside a payload used to compute a cut position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosBase {
    /// Absolute offset from the start of the payload.
    Abs,
    /// Start of the hostname (TLS SNI value or HTTP Host value).
    Host,
    /// Middle of the hostname.
    HostMid,
    /// End of the hostname.
    HostEnd,
}

/// A cut position such as `"1"`, `"sni"`, `"sni+2"`, `"host_mid"`, `"sni_end-1"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PosSpec {
    pub base: PosBase,
    pub offset: i32,
}

impl PosSpec {
    pub const fn abs(n: i32) -> Self {
        PosSpec { base: PosBase::Abs, offset: n }
    }

    /// Resolves to an absolute offset into a payload of `len` bytes whose hostname spans
    /// `host` (start, length). Returns `None` when the position cannot be resolved or would
    /// not split the payload into two non-empty parts.
    pub fn resolve(&self, len: usize, host: Option<(usize, usize)>) -> Option<usize> {
        let base: i64 = match self.base {
            PosBase::Abs => 0,
            PosBase::Host => host?.0 as i64,
            PosBase::HostMid => {
                let (s, l) = host?;
                (s + l / 2) as i64
            }
            PosBase::HostEnd => {
                let (s, l) = host?;
                (s + l) as i64
            }
        };
        let pos = base + self.offset as i64;
        if pos <= 0 || pos >= len as i64 {
            None
        } else {
            Some(pos as usize)
        }
    }
}

impl FromStr for PosSpec {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim().to_ascii_lowercase();
        if let Ok(n) = s.parse::<i32>() {
            return Ok(PosSpec::abs(n));
        }
        let split_at = s.find(['+', '-']);
        let (name, off) = match split_at {
            Some(i) => (&s[..i], &s[i..]),
            None => (s.as_str(), ""),
        };
        let base = match name {
            "sni" | "host" => PosBase::Host,
            "sni_mid" | "host_mid" | "mid" => PosBase::HostMid,
            "sni_end" | "host_end" | "end" => PosBase::HostEnd,
            "abs" => PosBase::Abs,
            other => return Err(format!("unknown position base '{other}'")),
        };
        let offset = if off.is_empty() {
            0
        } else {
            off.parse::<i32>().map_err(|e| format!("bad offset '{off}': {e}"))?
        };
        Ok(PosSpec { base, offset })
    }
}

impl fmt::Display for PosSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.base {
            PosBase::Abs => return write!(f, "{}", self.offset),
            PosBase::Host => "sni",
            PosBase::HostMid => "sni_mid",
            PosBase::HostEnd => "sni_end",
        };
        if self.offset == 0 {
            write!(f, "{name}")
        } else {
            write!(f, "{name}{:+}", self.offset)
        }
    }
}

impl Serialize for PosSpec {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for PosSpec {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Num(i32),
            Str(String),
        }
        match Raw::deserialize(d)? {
            Raw::Num(n) => Ok(PosSpec::abs(n)),
            Raw::Str(s) => s.parse().map_err(serde::de::Error::custom),
        }
    }
}

/// HTTP (plain port-80 style) request manipulations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpTricks {
    /// `Host:` → `hOsT:`
    pub header_mixcase: bool,
    /// `example.com` → `eXaMpLe.CoM` (hostnames are case-insensitive)
    pub domain_mixcase: bool,
    /// `Host: example.com` → `Host:example.com`
    pub remove_space: bool,
}

impl HttpTricks {
    pub fn any(&self) -> bool {
        self.header_mixcase || self.domain_mixcase || self.remove_space
    }
}

/// A complete DPI-evasion strategy as understood by the Rust engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strategy {
    pub mode: DesyncMode,
    /// Cut points for split/disorder/oob. Evaluated on the original payload.
    pub positions: Vec<PosSpec>,
    /// Split the TLS ClientHello record into two TLS records at this position (`tlsrec`).
    pub tls_record_split: Option<PosSpec>,
    pub http: HttpTricks,
    /// TTL / hop limit for the "lost" first segment in disorder modes.
    pub disorder_ttl: u8,
    /// Pause between segments (ms). Small values (1-10) help on some DPI boxes.
    pub delay_ms: u64,
    /// Byte sent as TCP urgent data in OOB modes.
    pub oob_byte: u8,
    /// Apply to TLS ClientHello payloads.
    pub apply_tls: bool,
    /// Apply to plain HTTP requests.
    pub apply_http: bool,
    /// Show this hostname to the DPI in a decoy ClientHello (see `crate::fake`). Off when unset.
    pub fake_sni: Option<String>,
    /// TTL of the decoy. If it reaches the server the connection breaks, so keep it low.
    pub fake_ttl: u8,
}

impl Default for Strategy {
    fn default() -> Self {
        Strategy {
            mode: DesyncMode::None,
            positions: Vec::new(),
            tls_record_split: None,
            http: HttpTricks::default(),
            disorder_ttl: 1,
            delay_ms: 0,
            oob_byte: b'a',
            apply_tls: true,
            apply_http: true,
            fake_sni: None,
            fake_ttl: 5,
        }
    }
}

impl Strategy {
    pub fn is_noop(&self) -> bool {
        (self.mode == DesyncMode::None || self.positions.is_empty())
            && self.tls_record_split.is_none()
            && !self.http.any()
            && self.fake_sni.is_none()
    }
}

/// Encrypted DNS settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DnsConfig {
    /// `cloudflare`, `google`, `quad9`, `adguard` or `custom`.
    pub provider: String,
    /// Full `https://host[:port]/path` URL when `provider == "custom"`.
    pub custom_url: Option<String>,
    /// Optional bootstrap IPs for the custom DoH host (avoids plaintext DNS lookups).
    pub bootstrap: Vec<String>,
    /// Answer AAAA queries with NODATA (part of the IPv6 leak protection).
    pub block_aaaa: bool,
    pub cache_size: usize,
    pub timeout_ms: u64,
}

impl Default for DnsConfig {
    fn default() -> Self {
        DnsConfig {
            provider: "cloudflare".into(),
            custom_url: None,
            bootstrap: Vec::new(),
            block_aaaa: false,
            cache_size: 2048,
            timeout_ms: 5000,
        }
    }
}

/// Decoy datagrams sent before the first real datagram of a UDP flow (see `crate::udp`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UdpFake {
    pub enabled: bool,
    /// Number of decoys per flow (at most 20).
    pub count: u8,
    /// TTL of the decoys: high enough to pass the DPI, low enough to expire before the server.
    pub ttl: u8,
}

impl Default for UdpFake {
    fn default() -> Self {
        UdpFake { enabled: false, count: 6, ttl: 6 }
    }
}

/// Top level engine configuration passed when the tunnel starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    pub strategy: Strategy,
    pub dns: DnsConfig,
    /// Reset IPv6 TCP connections and drop IPv6 UDP so apps fall back to IPv4.
    pub block_ipv6: bool,
    /// Drop UDP/443 so browsers fall back from QUIC to TCP+TLS where desync works.
    pub block_quic: bool,
    pub mtu: u16,
    /// How long to wait for the client's first bytes before relaying unmodified (ms).
    pub first_packet_timeout_ms: u64,
    pub connect_timeout_ms: u64,
    pub udp_idle_timeout_s: u64,
    pub tcp_idle_timeout_s: u64,
    /// Domains (and their subdomains) whose connections are relayed without desync.
    pub bypass_domains: Vec<String>,
    pub udp_fake: UdpFake,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            strategy: Strategy::default(),
            dns: DnsConfig::default(),
            block_ipv6: false,
            block_quic: true,
            mtu: 1500,
            first_packet_timeout_ms: 400,
            connect_timeout_ms: 10_000,
            udp_idle_timeout_s: 60,
            tcp_idle_timeout_s: 600,
            bypass_domains: Vec::new(),
            udp_fake: UdpFake::default(),
        }
    }
}

impl EngineConfig {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_config_bypass_list_is_optional() {
        let old: EngineConfig = EngineConfig::from_json(r#"{"block_quic":false}"#).unwrap();
        assert!(old.bypass_domains.is_empty());
        let new = EngineConfig::from_json(r#"{"bypass_domains":["gov.tr","*.google.com"]}"#).unwrap();
        assert_eq!(new.bypass_domains, vec!["gov.tr", "*.google.com"]);
    }

    #[test]
    fn udp_fake_is_off_by_default() {
        assert!(!EngineConfig::from_json("{}").unwrap().udp_fake.enabled);
        let on = EngineConfig::from_json(r#"{"udp_fake":{"enabled":true}}"#).unwrap().udp_fake;
        assert_eq!(on, UdpFake { enabled: true, ..Default::default() });
    }

    #[test]
    fn pos_spec_parsing() {
        assert_eq!("1".parse::<PosSpec>().unwrap(), PosSpec::abs(1));
        assert_eq!("sni".parse::<PosSpec>().unwrap(), PosSpec { base: PosBase::Host, offset: 0 });
        assert_eq!("sni+2".parse::<PosSpec>().unwrap(), PosSpec { base: PosBase::Host, offset: 2 });
        assert_eq!("host_mid-1".parse::<PosSpec>().unwrap(), PosSpec { base: PosBase::HostMid, offset: -1 });
        assert!("bogus".parse::<PosSpec>().is_err());
        for s in ["3", "sni", "sni+2", "sni_mid-1", "sni_end"] {
            assert_eq!(s.parse::<PosSpec>().unwrap().to_string(), s);
        }
    }

    #[test]
    fn pos_resolve() {
        let host = Some((10, 8));
        assert_eq!(PosSpec::abs(1).resolve(100, host), Some(1));
        assert_eq!(PosSpec::abs(0).resolve(100, host), None);
        assert_eq!(PosSpec::abs(100).resolve(100, host), None);
        assert_eq!("sni+1".parse::<PosSpec>().unwrap().resolve(100, host), Some(11));
        assert_eq!("sni_mid".parse::<PosSpec>().unwrap().resolve(100, host), Some(14));
        assert_eq!("sni_end".parse::<PosSpec>().unwrap().resolve(100, host), Some(18));
        assert_eq!("sni".parse::<PosSpec>().unwrap().resolve(100, None), None);
    }

    #[test]
    fn strategy_json_roundtrip() {
        let json = r#"{"mode":"disorder","positions":[1,"sni+1"],"tls_record_split":"sni","disorder_ttl":3}"#;
        let s: Strategy = serde_json::from_str(json).unwrap();
        assert_eq!(s.mode, DesyncMode::Disorder);
        assert_eq!(s.positions.len(), 2);
        assert_eq!(s.disorder_ttl, 3);
        assert!(s.apply_tls);
        let back: Strategy = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(s, back);
    }
}
