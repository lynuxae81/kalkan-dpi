//! Minimal DNS wire-format helpers (RFC 1035) — just what the resolver needs.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub const TYPE_A: u16 = 1;
pub const TYPE_AAAA: u16 = 28;
pub const TYPE_HTTPS: u16 = 65;
const HEADER: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: u16,
    /// Lower-cased name without the trailing dot.
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
    /// Offset just after the (first) question section.
    pub end: usize,
}

/// Reads a (possibly compressed) name starting at `pos`. Returns (name, position after it).
fn read_name(msg: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut after: Option<usize> = None;
    let mut jumps = 0;
    loop {
        let len = *msg.get(pos)? as usize;
        if len == 0 {
            pos += 1;
            break;
        }
        if len & 0xC0 == 0xC0 {
            let ptr = ((len & 0x3F) << 8) | *msg.get(pos + 1)? as usize;
            if after.is_none() {
                after = Some(pos + 2);
            }
            jumps += 1;
            if jumps > 16 || ptr >= msg.len() {
                return None;
            }
            pos = ptr;
            continue;
        }
        if len > 63 {
            return None;
        }
        let label = msg.get(pos + 1..pos + 1 + len)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        pos += 1 + len;
    }
    Some((labels.join("."), after.unwrap_or(pos)))
}

fn u16_at(msg: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*msg.get(pos)?, *msg.get(pos + 1)?]))
}

fn u32_at(msg: &[u8], pos: usize) -> Option<u32> {
    let b = msg.get(pos..pos + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Parses the header and first question of a query.
pub fn parse_question(msg: &[u8]) -> Option<Question> {
    if msg.len() < HEADER {
        return None;
    }
    let id = u16_at(msg, 0)?;
    let qdcount = u16_at(msg, 4)?;
    if qdcount == 0 {
        return None;
    }
    let (name, p) = read_name(msg, HEADER)?;
    let qtype = u16_at(msg, p)?;
    let qclass = u16_at(msg, p + 2)?;
    Some(Question { id, name, qtype, qclass, end: p + 4 })
}

pub fn rcode(msg: &[u8]) -> Option<u8> {
    msg.get(3).map(|b| b & 0x0F)
}

/// Copies `msg` with a different transaction id.
pub fn with_id(msg: &[u8], id: u16) -> Vec<u8> {
    let mut out = msg.to_vec();
    if out.len() >= 2 {
        out[..2].copy_from_slice(&id.to_be_bytes());
    }
    out
}

fn response_skeleton(query: &[u8], rcode: u8) -> Option<Vec<u8>> {
    let q = parse_question(query)?;
    let mut out = query[..q.end].to_vec();
    out[2] = 0x80 | (query[2] & 0x79); // QR=1, keep opcode + RD
    out[3] = 0x80 | (rcode & 0x0F); // RA=1
    out[4..6].copy_from_slice(&1u16.to_be_bytes());
    out[6..12].fill(0);
    Some(out)
}

/// NOERROR with no answers (NODATA) — used to suppress AAAA when IPv6 is blocked.
pub fn nodata_response(query: &[u8]) -> Option<Vec<u8>> {
    response_skeleton(query, 0)
}

pub fn servfail_response(query: &[u8]) -> Option<Vec<u8>> {
    response_skeleton(query, 2)
}

/// Builds a recursive query for `name`.
pub fn build_query(id: u16, name: &str, qtype: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + name.len() + 6);
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() {
            continue;
        }
        out.push(label.len().min(63) as u8);
        out.extend_from_slice(&label.as_bytes()[..label.len().min(63)]);
    }
    out.push(0);
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out
}

/// A resource record from the answer section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub rtype: u16,
    pub ttl: u32,
    pub rdata: Vec<u8>,
}

/// Parses the answer section of a response.
pub fn answers(msg: &[u8]) -> Option<Vec<Answer>> {
    let qd = u16_at(msg, 4)? as usize;
    let an = u16_at(msg, 6)? as usize;
    let mut pos = HEADER;
    for _ in 0..qd {
        let (_, p) = read_name(msg, pos)?;
        pos = p + 4;
    }
    let mut out = Vec::with_capacity(an);
    for _ in 0..an {
        let (_, p) = read_name(msg, pos)?;
        let rtype = u16_at(msg, p)?;
        let ttl = u32_at(msg, p + 4)?;
        let rdlen = u16_at(msg, p + 8)? as usize;
        let rdata = msg.get(p + 10..p + 10 + rdlen)?.to_vec();
        out.push(Answer { rtype, ttl, rdata });
        pos = p + 10 + rdlen;
    }
    Some(out)
}

/// Minimum TTL of the answers (None when there are no answers).
pub fn min_ttl(msg: &[u8]) -> Option<u32> {
    answers(msg)?.iter().map(|a| a.ttl).min()
}

/// IP addresses contained in A/AAAA answers.
pub fn addresses(msg: &[u8]) -> Vec<IpAddr> {
    answers(msg)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| match (a.rtype, a.rdata.len()) {
            (TYPE_A, 4) => Some(IpAddr::V4(Ipv4Addr::new(a.rdata[0], a.rdata[1], a.rdata[2], a.rdata[3]))),
            (TYPE_AAAA, 16) => {
                let b: [u8; 16] = a.rdata.try_into().ok()?;
                Some(IpAddr::V6(Ipv6Addr::from(b)))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A response for example.com A with a compressed name pointer and TTL 300.
    fn sample_response() -> Vec<u8> {
        let mut r = build_query(0xBEEF, "Example.COM", TYPE_A);
        r[2] = 0x81;
        r[3] = 0x80;
        r[7] = 1; // ancount
        r.extend_from_slice(&[0xC0, 0x0C]); // pointer to question name
        r.extend_from_slice(&TYPE_A.to_be_bytes());
        r.extend_from_slice(&1u16.to_be_bytes());
        r.extend_from_slice(&300u32.to_be_bytes());
        r.extend_from_slice(&4u16.to_be_bytes());
        r.extend_from_slice(&[93, 184, 216, 34]);
        r
    }

    #[test]
    fn question_roundtrip() {
        let q = build_query(7, "discord.com", TYPE_AAAA);
        let p = parse_question(&q).unwrap();
        assert_eq!((p.id, p.name.as_str(), p.qtype, p.qclass, p.end), (7, "discord.com", TYPE_AAAA, 1, q.len()));
    }

    #[test]
    fn answers_with_compression() {
        let r = sample_response();
        assert_eq!(parse_question(&r).unwrap().name, "example.com");
        assert_eq!(min_ttl(&r), Some(300));
        assert_eq!(addresses(&r), vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))]);
        assert_eq!(rcode(&r), Some(0));
        assert_eq!(&with_id(&r, 1)[..2], &[0, 1]);
    }

    #[test]
    fn synthetic_responses() {
        let q = build_query(42, "ipv6.example", TYPE_AAAA);
        let nd = nodata_response(&q).unwrap();
        assert_eq!(&nd[..2], &42u16.to_be_bytes());
        assert_eq!(nd[2] & 0x80, 0x80);
        assert_eq!(rcode(&nd), Some(0));
        assert_eq!(answers(&nd).unwrap().len(), 0);
        assert_eq!(rcode(&servfail_response(&q).unwrap()), Some(2));
        assert!(parse_question(&[0u8; 5]).is_none());
    }
}
