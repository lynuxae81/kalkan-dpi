//! Plain HTTP request inspection and Host header manipulation.

use crate::config::HttpTricks;

const METHODS: [&[u8]; 9] = [
    b"GET ", b"POST ", b"HEAD ", b"PUT ", b"DELETE ", b"OPTIONS ", b"PATCH ", b"CONNECT ", b"TRACE ",
];

/// Returns true when the payload starts with an HTTP/1.x request line.
pub fn is_http_request(data: &[u8]) -> bool {
    METHODS.iter().any(|m| data.starts_with(m))
}

/// True once the full request header block has been received.
pub fn headers_complete(data: &[u8]) -> bool {
    data.windows(4).any(|w| w == b"\r\n\r\n")
}

/// Location of the `Host` header inside a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostHeader {
    /// Offset of the `H` of `Host:`.
    pub name_offset: usize,
    /// Offset of the first byte of the host value.
    pub value_offset: usize,
    pub value_len: usize,
    pub host: String,
}

pub fn find_host(data: &[u8]) -> Option<HostHeader> {
    let mut i = 0;
    while i + 7 < data.len() {
        if data[i] == b'\r' && data[i + 1] == b'\n' {
            let line = i + 2;
            if data.len() >= line + 5 && data[line..line + 5].eq_ignore_ascii_case(b"host:") {
                let mut v = line + 5;
                while v < data.len() && (data[v] == b' ' || data[v] == b'\t') {
                    v += 1;
                }
                let mut end = v;
                while end < data.len() && data[end] != b'\r' && data[end] != b'\n' {
                    end += 1;
                }
                // Strip an optional :port from the reported hostname, keep raw length.
                let raw = std::str::from_utf8(&data[v..end]).ok()?.trim_end();
                let host = raw.rsplit_once(':').map(|(h, _)| h).unwrap_or(raw).to_string();
                return Some(HostHeader {
                    name_offset: line,
                    value_offset: v,
                    value_len: host.len(),
                    host,
                });
            }
            if data[line..].starts_with(b"\r\n") {
                break; // end of headers
            }
        }
        i += 1;
    }
    None
}

fn mixcase(bytes: &mut [u8]) {
    for (i, b) in bytes.iter_mut().enumerate() {
        if b.is_ascii_alphabetic() {
            *b = if i % 2 == 0 { b.to_ascii_lowercase() } else { b.to_ascii_uppercase() };
        }
    }
}

/// Applies the configured tricks. Returns the modified request (or a copy if nothing applied).
pub fn apply_tricks(data: &[u8], tricks: &HttpTricks) -> Vec<u8> {
    let mut out = data.to_vec();
    let Some(h) = find_host(&out) else { return out };
    if tricks.domain_mixcase {
        mixcase(&mut out[h.value_offset..h.value_offset + h.value_len]);
    }
    if tricks.header_mixcase {
        // "Host" -> "hOsT"
        mixcase(&mut out[h.name_offset..h.name_offset + 4]);
    }
    if tricks.remove_space {
        let colon = h.name_offset + 5;
        if colon < h.value_offset {
            out.drain(colon..h.value_offset);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQ: &[u8] = b"GET /index.html HTTP/1.1\r\nUser-Agent: x\r\nHost: Example.com:8080\r\nAccept: */*\r\n\r\n";

    #[test]
    fn detects_and_finds_host() {
        assert!(is_http_request(REQ));
        assert!(!is_http_request(b"\x16\x03\x01"));
        assert!(headers_complete(REQ));
        let h = find_host(REQ).unwrap();
        assert_eq!(h.host, "Example.com");
        assert_eq!(&REQ[h.value_offset..h.value_offset + h.value_len], b"Example.com");
    }

    #[test]
    fn tricks_keep_request_parsable() {
        let t = HttpTricks { header_mixcase: true, domain_mixcase: true, remove_space: true };
        let out = apply_tricks(REQ, &t);
        let s = std::str::from_utf8(&out).unwrap();
        assert!(s.contains("\r\nhOsT:eXaMpLe.cOm:8080\r\n"), "{s}");
        let h = find_host(&out).unwrap();
        assert!(h.host.eq_ignore_ascii_case("example.com"));
        assert_eq!(out.len(), REQ.len() - 1);
    }
}
