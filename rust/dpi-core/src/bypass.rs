//! Bypass list: hosts whose connections are relayed untouched (no desync).

/// Matches hostnames against a list of domains on label boundaries:
/// `gov.tr` matches `gov.tr` and `www.turkiye.gov.tr`, but not `evilgov.tr`.
#[derive(Debug, Clone, Default)]
pub struct DomainMatcher {
    /// Normalized domains (lowercase, no leading `*.`/`.`, no trailing `.`).
    domains: Vec<String>,
}

/// Normalizes a list entry; `None` for empty or malformed input.
pub fn normalize(entry: &str) -> Option<String> {
    let mut d = entry.trim().to_ascii_lowercase();
    if let Some(rest) = d.strip_prefix("*.") {
        d = rest.to_string();
    }
    let d = d.trim_start_matches('.').trim_end_matches('.');
    if d.is_empty() || d.len() > 253 {
        return None;
    }
    let valid = d.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    valid.then(|| d.to_string())
}

impl DomainMatcher {
    pub fn new<I, S>(entries: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut domains: Vec<String> = entries.into_iter().filter_map(|e| normalize(e.as_ref())).collect();
        domains.sort();
        domains.dedup();
        DomainMatcher { domains }
    }

    pub fn is_empty(&self) -> bool {
        self.domains.is_empty()
    }

    pub fn len(&self) -> usize {
        self.domains.len()
    }

    /// True when `host` (SNI or HTTP Host, optionally with `:port`) is in the list.
    pub fn matches(&self, host: &str) -> bool {
        if self.domains.is_empty() {
            return false;
        }
        let host = strip_port(host.trim()).trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty() {
            return false;
        }
        self.domains.iter().any(|d| {
            host == *d || (host.len() > d.len() && host.ends_with(d.as_str()) && host.as_bytes()[host.len() - d.len() - 1] == b'.')
        })
    }
}

fn strip_port(host: &str) -> &str {
    if host.starts_with('[') {
        // IPv6 literal: "[::1]:443"
        return host.split(']').next().map(|h| &h[1..]).unwrap_or(host);
    }
    match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') && p.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => host,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(list: &[&str]) -> DomainMatcher {
        DomainMatcher::new(list.iter().copied())
    }

    #[test]
    fn suffix_on_label_boundary() {
        let d = m(&["gov.tr"]);
        assert!(d.matches("gov.tr"));
        assert!(d.matches("www.turkiye.gov.tr"));
        assert!(!d.matches("evilgov.tr"));
        assert!(!d.matches("gov.tr.evil.com"));
        assert!(!d.matches("tr"));
    }

    #[test]
    fn case_trailing_dot_and_port() {
        let d = m(&["Google.COM."]);
        assert!(d.matches("WWW.google.com"));
        assert!(d.matches("www.google.com."));
        assert!(d.matches("google.com:443"));
        assert!(!d.matches("google.co"));
    }

    #[test]
    fn wildcard_and_dot_prefix() {
        let d = m(&["*.youtube.com", ".ytimg.com"]);
        assert!(d.matches("youtube.com"));
        assert!(d.matches("m.youtube.com"));
        assert!(d.matches("i.ytimg.com"));
        assert!(!d.matches("notyoutube.com"));
    }

    #[test]
    fn empty_and_invalid_entries() {
        let d = m(&[]);
        assert!(d.is_empty());
        assert!(!d.matches("gov.tr"));
        let d = m(&["", "  ", ".", "*.", "a..b", "-bad.com", "sp ace.com", "ok.com", "OK.com"]);
        assert_eq!(d.len(), 1);
        assert!(d.matches("x.ok.com"));
        assert!(!d.matches(""));
    }

    #[test]
    fn normalize_entries() {
        assert_eq!(normalize(" *.Gov.TR. ").as_deref(), Some("gov.tr"));
        assert_eq!(normalize(".edu.tr").as_deref(), Some("edu.tr"));
        assert_eq!(normalize("http://x.com"), None);
    }
}
