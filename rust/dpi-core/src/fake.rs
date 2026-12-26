//! Fake SNI: the DPI sees a ClientHello for an allowed site, the server only the real one.
//!
//! All but the last byte of the payload is first sent with decoy content and a low TTL, so it
//! passes the DPI box and expires before the server. The kernel still holds those bytes as unacked
//! data. It sends them from the pages of an in-memory file without copying, so once that file is
//! overwritten with the real bytes, its ordinary retransmission delivers the real ClientHello.
//! Needs no root and no raw sockets, but is specific to the Linux kernel.

const RECORD_HEADER: usize = 5;
const HANDSHAKE_HEADER: usize = 4;

fn random_bytes<const N: usize>() -> [u8; N] {
    use std::hash::{BuildHasher, Hasher};
    // Only has to look random on the wire; no security depends on it.
    let mut out = [0u8; N];
    for chunk in out.chunks_mut(8) {
        let r = std::collections::hash_map::RandomState::new().build_hasher().finish().to_be_bytes();
        chunk.copy_from_slice(&r[..chunk.len()]);
    }
    out
}

fn extension(ty: u16, body: &[u8]) -> Vec<u8> {
    let mut e = Vec::with_capacity(4 + body.len());
    e.extend_from_slice(&ty.to_be_bytes());
    e.extend_from_slice(&(body.len() as u16).to_be_bytes());
    e.extend_from_slice(body);
    e
}

/// Builds a well-formed ClientHello for `host` that is exactly `len` bytes long, using the padding
/// extension. `None` when `len` is too small, or too big for one TLS record.
pub fn client_hello(host: &str, len: usize) -> Option<Vec<u8>> {
    build_hello(host, len, false)
}

fn build_hello(host: &str, len: usize, quic: bool) -> Option<Vec<u8>> {
    if len > RECORD_HEADER + (1 << 14) {
        return None;
    }
    let mut hello = vec![0x03, 0x03];
    hello.extend_from_slice(&random_bytes::<32>());
    hello.push(32);
    hello.extend_from_slice(&random_bytes::<32>());
    let suites: [u16; 9] = [0x1301, 0x1302, 0x1303, 0xc02b, 0xc02f, 0xc02c, 0xc030, 0xcca9, 0xcca8];
    hello.extend_from_slice(&((suites.len() * 2) as u16).to_be_bytes());
    hello.extend(suites.iter().flat_map(|s| s.to_be_bytes()));
    hello.extend_from_slice(&[1, 0]); // no compression

    let name_len = host.len() as u16;
    let mut sni = (name_len + 3).to_be_bytes().to_vec();
    sni.push(0);
    sni.extend_from_slice(&name_len.to_be_bytes());
    sni.extend_from_slice(host.as_bytes());
    let mut exts = extension(0, &sni);

    let mut key_share = vec![0, 36, 0, 0x1d, 0, 32];
    key_share.extend_from_slice(&random_bytes::<32>());
    let alpn: &[u8] = if quic { b"\x00\x03\x02h3" } else { b"\x00\x0c\x02h2\x08http/1.1" };
    let mut optional = vec![
        extension(43, &[4, 3, 4, 3, 3]),                                     // supported_versions
        extension(10, &[0, 6, 0, 0x1d, 0, 0x17, 0, 0x18]),                   // supported_groups
        extension(13, &[0, 8, 4, 3, 8, 4, 4, 1, 5, 3]),                      // signature_algorithms
        extension(51, &key_share),                                           // key_share
        extension(45, &[1, 1]),                                              // psk_key_exchange_modes
        extension(16, alpn),                  // alpn
        extension(11, &[1, 0]),                                              // ec_point_formats
    ];
    if quic {
        optional.push(extension(57, &[0x0f, 0])); // transport parameters: empty source connection id
    }
    let fixed = RECORD_HEADER + HANDSHAKE_HEADER + hello.len() + 2;
    // 4 bytes stay reserved for the header of the padding extension.
    let mut room = len.checked_sub(fixed + exts.len() + 4)?;
    for e in optional {
        if e.len() <= room {
            room -= e.len();
            exts.extend_from_slice(&e);
        }
    }
    exts.extend_from_slice(&extension(21, &vec![0; room]));
    hello.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    hello.extend_from_slice(&exts);

    let mut out = vec![0x16, 0x03, 0x01];
    out.extend_from_slice(&((hello.len() + HANDSHAKE_HEADER) as u16).to_be_bytes());
    out.push(1);
    out.extend_from_slice(&(hello.len() as u32).to_be_bytes()[1..]);
    out.extend_from_slice(&hello);
    debug_assert_eq!(out.len(), len);
    Some(out)
}

/// Size of the QUIC decoy datagram; clients must pad Initial packets to at least this.
const QUIC_INITIAL_LEN: usize = 1200;

/// Builds a QUIC v1 Initial packet that carries a ClientHello for `host`. Initial packets are
/// encrypted with keys derived from the packet itself, so a DPI box can read the name.
pub fn quic_initial(host: &str) -> Option<Vec<u8>> {
    let hello = build_hello(host, 600, true)?;
    let hello = &hello[RECORD_HEADER..];
    let dcid = random_bytes::<8>();
    let keys = initial_keys(&dcid, rustls::Side::Client)?.local;
    const PN_LEN: usize = 4;
    let tag_len = keys.packet.tag_len();

    let mut packet = vec![0xc0 | (PN_LEN as u8 - 1), 0, 0, 0, 1, dcid.len() as u8];
    packet.extend_from_slice(&dcid);
    packet.extend_from_slice(&[0, 0]); // no source connection id, no token
    let pn_at = packet.len() + 2;
    packet.extend_from_slice(&varint2(QUIC_INITIAL_LEN - pn_at));
    packet.extend_from_slice(&[0; PN_LEN]);

    let mut payload = vec![0x06, 0]; // CRYPTO frame at offset 0
    payload.extend_from_slice(&varint2(hello.len()));
    payload.extend_from_slice(hello);
    payload.resize(QUIC_INITIAL_LEN - packet.len() - tag_len, 0); // PADDING frames
    let tag = keys.packet.encrypt_in_place(0, &packet, &mut payload).ok()?;
    packet.extend_from_slice(&payload);
    packet.extend_from_slice(tag.as_ref());

    let (head, body) = packet.split_at_mut(pn_at);
    let (pn, sample) = body.split_at_mut(PN_LEN);
    keys.header.encrypt_in_place(&sample[..keys.header.sample_len()], &mut head[0], pn).ok()?;
    Some(packet)
}

/// Two-byte QUIC variable-length integer (values below 16384).
fn varint2(v: usize) -> [u8; 2] {
    (v as u16 | 0x4000).to_be_bytes()
}

fn initial_keys(dcid: &[u8], side: rustls::Side) -> Option<rustls::quic::Keys> {
    let provider = crate::doh::crypto_provider();
    let suite = provider.cipher_suites.iter().find_map(|s| match s {
        rustls::SupportedCipherSuite::Tls13(t) if t.common.suite == rustls::CipherSuite::TLS13_AES_128_GCM_SHA256 => Some(*t),
        _ => None,
    })?;
    Some(rustls::quic::Keys::initial(rustls::quic::Version::V1, suite, suite.quic?, dcid, side))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) use linux::{supported, SwapFile};

#[cfg(any(target_os = "linux", target_os = "android"))]
mod linux {
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::FileExt;
    use std::sync::OnceLock;

    /// From Linux 4.17 on, TCP always references the pages given to it. Older kernels may copy
    /// them, and a copied decoy would be retransmitted to the server.
    pub fn supported() -> bool {
        static OK: OnceLock<bool> = OnceLock::new();
        *OK.get_or_init(|| std::fs::read_to_string("/proc/sys/kernel/osrelease").ok().or_else(uname_release).is_some_and(|r| is_new_enough(&r)))
    }

    fn uname_release() -> Option<String> {
        // SAFETY: `utsname` is plain old data that uname fills with NUL-terminated strings.
        unsafe {
            let mut u: libc::utsname = std::mem::zeroed();
            if libc::uname(&mut u) != 0 {
                return None;
            }
            Some(std::ffi::CStr::from_ptr(u.release.as_ptr()).to_string_lossy().into_owned())
        }
    }

    pub(super) fn is_new_enough(release: &str) -> bool {
        let mut n = release.split(|c: char| !c.is_ascii_digit()).map(|p| p.parse::<u32>().unwrap_or(0));
        (n.next().unwrap_or(0), n.next().unwrap_or(0)) >= (4, 17)
    }

    /// In-memory file whose pages are queued on a socket without being copied.
    pub struct SwapFile(File);

    impl SwapFile {
        pub fn new(content: &[u8]) -> io::Result<Self> {
            // SAFETY: the name is NUL-terminated; a non-negative result is a new fd that we own.
            let file = unsafe {
                let fd = libc::syscall(libc::SYS_memfd_create, c"k".as_ptr(), libc::MFD_CLOEXEC);
                if fd < 0 {
                    return Err(io::Error::last_os_error());
                }
                File::from_raw_fd(fd as i32)
            };
            file.write_all_at(content, 0)?;
            Ok(SwapFile(file))
        }

        /// Replaces the content in place, including in segments that are already queued.
        pub fn replace(&self, content: &[u8]) -> io::Result<()> {
            self.0.write_all_at(content, 0)
        }

        /// Queues bytes `from..to` on `sock` and returns how many the kernel accepted.
        pub fn send(&self, sock: &impl AsRawFd, from: usize, to: usize) -> usize {
            let mut off = from as libc::off_t;
            while (off as usize) < to {
                // SAFETY: both descriptors are open and `off` outlives the call.
                let n = unsafe { libc::sendfile(sock.as_raw_fd(), self.0.as_raw_fd(), &mut off, to - off as usize) };
                if n <= 0 {
                    break;
                }
            }
            off as usize - from
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls;

    #[test]
    fn decoy_has_requested_length_and_sni() {
        for len in [160, 200, 237, 238, 300, 517, 1800, 16389] {
            let ch = client_hello("www.google.com", len).unwrap();
            assert_eq!(ch.len(), len);
            assert_eq!(tls::record_len(&ch), Some(len));
            assert_eq!(tls::parse_sni(&ch).unwrap().host, "www.google.com");
        }
        assert!(client_hello("www.google.com", 100).is_none());
        assert!(client_hello("www.google.com", 16390).is_none());
    }

    /// A real TLS server must be able to parse the decoy, so a strict DPI can too.
    #[test]
    fn decoy_is_valid_tls() {
        for len in [300, 517, 1800] {
            let ch = client_hello("www.google.com", len).unwrap();
            let mut acceptor = rustls::server::Acceptor::default();
            acceptor.read_tls(&mut ch.as_slice()).unwrap();
            let accepted = acceptor.accept().map_err(|(e, _)| e).unwrap().expect("complete ClientHello");
            assert_eq!(accepted.client_hello().server_name(), Some("www.google.com"));
        }
    }

    /// Opens the packet the way a QUIC server (or a DPI box) does.
    #[test]
    fn quic_decoy_can_be_decrypted() {
        let mut p = quic_initial("www.google.com").unwrap();
        assert_eq!(p.len(), 1200);
        assert_eq!(p[1..6], [0, 0, 0, 1, 8]);
        let keys = initial_keys(&p[6..14], rustls::Side::Server).unwrap().remote;
        let pn_at = 18;
        let (head, body) = p.split_at_mut(pn_at);
        let (pn, sample) = body.split_at_mut(4);
        keys.header.decrypt_in_place(&sample[..keys.header.sample_len()], &mut head[0], pn).unwrap();
        assert_eq!(p[0], 0xc3);
        assert_eq!(u16::from_be_bytes([p[16], p[17]]) & 0x3fff, 1200 - 18);
        let (header, payload) = p.split_at_mut(pn_at + 4);
        let plain = keys.packet.decrypt_in_place(0, header, payload).unwrap();
        assert_eq!(plain[..2], [6, 0]);
        let len = (u16::from_be_bytes([plain[2], plain[3]]) & 0x3fff) as usize;
        let mut record = vec![0x16, 3, 1];
        record.extend_from_slice(&(len as u16).to_be_bytes());
        record.extend_from_slice(&plain[4..4 + len]);
        assert_eq!(tls::parse_sni(&record).unwrap().host, "www.google.com");
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn kernel_versions() {
        assert!(linux::is_new_enough("5.10.198-android12-9-abc"));
        assert!(linux::is_new_enough("4.17.0"));
        assert!(!linux::is_new_enough("4.14.180-perf"));
        assert!(!linux::is_new_enough(""));
    }
}
