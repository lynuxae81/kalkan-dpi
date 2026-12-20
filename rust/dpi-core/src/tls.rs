//! TLS ClientHello inspection (SNI) and TLS record splitting.

/// TLS record content type for handshake messages.
pub const CONTENT_HANDSHAKE: u8 = 0x16;
const HANDSHAKE_CLIENT_HELLO: u8 = 0x01;
const EXT_SERVER_NAME: u16 = 0x0000;
const TLS_RECORD_HEADER: usize = 5;
/// Largest legal TLS plaintext record (2^14) plus header.
pub const MAX_RECORD: usize = 16384 + 2048 + TLS_RECORD_HEADER;

/// Location of the SNI hostname inside a payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SniInfo {
    pub host: String,
    /// Offset of the first hostname byte, relative to the start of the payload.
    pub offset: usize,
    pub len: usize,
}

/// Returns true when the payload starts like a TLS handshake record.
pub fn is_tls_handshake(data: &[u8]) -> bool {
    data.len() >= 3 && data[0] == CONTENT_HANDSHAKE && data[1] == 0x03 && data[2] <= 0x04
}

/// Total length (header + body) of the TLS record starting at `data[0]`, if known.
pub fn record_len(data: &[u8]) -> Option<usize> {
    if data.len() < TLS_RECORD_HEADER || !is_tls_handshake(data) {
        return None;
    }
    Some(TLS_RECORD_HEADER + u16::from_be_bytes([data[3], data[4]]) as usize)
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        let b = self.buf.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u24(&mut self) -> Option<usize> {
        let b = self.buf.get(self.pos..self.pos + 3)?;
        self.pos += 3;
        Some(((b[0] as usize) << 16) | ((b[1] as usize) << 8) | b[2] as usize)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        if self.pos + n > self.buf.len() {
            return None;
        }
        self.pos += n;
        Some(())
    }
}

/// Parses the SNI of a TLS ClientHello. Works on a partial payload as long as the
/// server_name extension is fully contained in the first record.
pub fn parse_sni(data: &[u8]) -> Option<SniInfo> {
    if !is_tls_handshake(data) {
        return None;
    }
    let mut r = Reader { buf: data, pos: 0 };
    r.skip(1)?; // content type
    r.skip(2)?; // legacy record version
    let rec_len = r.u16()? as usize;
    let rec_end = (TLS_RECORD_HEADER + rec_len).min(data.len());
    if r.u8()? != HANDSHAKE_CLIENT_HELLO {
        return None;
    }
    let _hs_len = r.u24()?;
    r.skip(2)?; // client version
    r.skip(32)?; // random
    let sid = r.u8()? as usize;
    r.skip(sid)?;
    let cs = r.u16()? as usize;
    r.skip(cs)?;
    let comp = r.u8()? as usize;
    r.skip(comp)?;
    let ext_total = r.u16()? as usize;
    let ext_end = (r.pos + ext_total).min(rec_end);
    while r.pos + 4 <= ext_end {
        let ext_type = r.u16()?;
        let ext_len = r.u16()? as usize;
        let ext_start = r.pos;
        if ext_type == EXT_SERVER_NAME {
            let _list_len = r.u16()?;
            let name_type = r.u8()?;
            let name_len = r.u16()? as usize;
            if name_type != 0 || name_len == 0 {
                return None;
            }
            let offset = r.pos;
            let bytes = data.get(offset..offset + name_len)?;
            let host = std::str::from_utf8(bytes).ok()?.to_string();
            return Some(SniInfo { host, offset, len: name_len });
        }
        r.pos = ext_start;
        r.skip(ext_len)?;
    }
    None
}

/// Splits the first TLS record of `data` into two records at absolute payload offset `at`
/// (the "tlsrec" trick). Bytes after the first record are kept unchanged.
/// Returns `None` if the split position is not strictly inside the record body.
pub fn split_record(data: &[u8], at: usize) -> Option<Vec<u8>> {
    let total = record_len(data)?;
    if total > data.len() || at <= TLS_RECORD_HEADER || at >= total {
        return None;
    }
    let first_body = at - TLS_RECORD_HEADER;
    let second_body = total - at;
    let mut out = Vec::with_capacity(data.len() + TLS_RECORD_HEADER);
    out.extend_from_slice(&data[..3]);
    out.extend_from_slice(&(first_body as u16).to_be_bytes());
    out.extend_from_slice(&data[TLS_RECORD_HEADER..at]);
    out.extend_from_slice(&data[..3]);
    out.extend_from_slice(&(second_body as u16).to_be_bytes());
    out.extend_from_slice(&data[at..total]);
    out.extend_from_slice(&data[total..]);
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;

    /// Produces a real ClientHello with rustls for the given host.
    pub fn client_hello(host: &str) -> Vec<u8> {
        let provider = crate::doh::crypto_provider();
        let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let cfg = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from(host.to_string()).unwrap();
        let mut conn = rustls::ClientConnection::new(Arc::new(cfg), name).unwrap();
        let mut out = Vec::new();
        conn.write_tls(&mut out).unwrap();
        out
    }

    #[test]
    fn parses_sni_from_real_client_hello() {
        let ch = client_hello("discord.com");
        assert!(is_tls_handshake(&ch));
        assert_eq!(record_len(&ch), Some(ch.len()));
        let sni = parse_sni(&ch).expect("sni");
        assert_eq!(sni.host, "discord.com");
        assert_eq!(&ch[sni.offset..sni.offset + sni.len], b"discord.com");
    }

    #[test]
    fn rejects_non_tls_and_truncated() {
        assert!(parse_sni(b"GET / HTTP/1.1\r\n").is_none());
        let ch = client_hello("example.org");
        let sni = parse_sni(&ch).unwrap();
        assert!(parse_sni(&ch[..sni.offset + 2]).is_none());
        assert!(parse_sni(&ch[..20]).is_none());
    }

    #[test]
    fn record_split_preserves_handshake_bytes() {
        let ch = client_hello("www.youtube.com");
        let sni = parse_sni(&ch).unwrap();
        let at = sni.offset + 2;
        let split = split_record(&ch, at).unwrap();
        assert_eq!(split.len(), ch.len() + 5);
        // Reassemble record bodies and compare with the original body.
        let l1 = u16::from_be_bytes([split[3], split[4]]) as usize;
        let body1 = &split[5..5 + l1];
        let h2 = 5 + l1;
        assert_eq!(&split[h2..h2 + 3], &ch[..3]);
        let l2 = u16::from_be_bytes([split[h2 + 3], split[h2 + 4]]) as usize;
        let body2 = &split[h2 + 5..h2 + 5 + l2];
        let mut joined = body1.to_vec();
        joined.extend_from_slice(body2);
        assert_eq!(&joined[..], &ch[5..]);
        assert!(split_record(&ch, 3).is_none());
        assert!(split_record(&ch, ch.len()).is_none());
    }
}
