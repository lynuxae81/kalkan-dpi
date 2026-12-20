//! DNS answering for queries captured from the tunnel: cache → policy → DoH.

use crate::dns;
use crate::doh::DohClient;
use crate::stats::Stats;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MIN_CACHE_TTL: u32 = 30;
const MAX_CACHE_TTL: u32 = 3600;
const NEGATIVE_TTL: u32 = 60;

type Key = (String, u16, u16);

struct Entry {
    response: Vec<u8>,
    expires: Instant,
}

pub struct Resolver {
    doh: DohClient,
    block_aaaa: bool,
    cache: Mutex<HashMap<Key, Entry>>,
    capacity: usize,
    stats: Arc<Stats>,
}

impl Resolver {
    pub fn new(doh: DohClient, block_aaaa: bool, capacity: usize, stats: Arc<Stats>) -> Self {
        Resolver { doh, block_aaaa, cache: Mutex::new(HashMap::new()), capacity: capacity.max(16), stats }
    }

    pub fn doh(&self) -> &DohClient {
        &self.doh
    }

    fn cached(&self, key: &Key) -> Option<Vec<u8>> {
        let mut cache = self.cache.lock().ok()?;
        match cache.get(key) {
            Some(e) if e.expires > Instant::now() => Some(e.response.clone()),
            Some(_) => {
                cache.remove(key);
                None
            }
            None => None,
        }
    }

    fn store(&self, key: Key, response: &[u8]) {
        let ttl = match dns::rcode(response) {
            Some(0) => dns::min_ttl(response).unwrap_or(NEGATIVE_TTL),
            Some(3) => NEGATIVE_TTL, // NXDOMAIN
            _ => return,
        }
        .clamp(MIN_CACHE_TTL, MAX_CACHE_TTL);
        if let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= self.capacity {
                let now = Instant::now();
                cache.retain(|_, e| e.expires > now);
                if cache.len() >= self.capacity {
                    // Still full: drop an arbitrary half rather than scanning for LRU.
                    let drop: Vec<Key> = cache.keys().take(self.capacity / 2).cloned().collect();
                    for k in drop {
                        cache.remove(&k);
                    }
                }
            }
            cache.insert(key, Entry { response: response.to_vec(), expires: Instant::now() + Duration::from_secs(ttl as u64) });
        }
    }

    /// Answers a raw DNS query. Always returns a response (SERVFAIL on failure) when the
    /// query is parseable, so apps never hang waiting for a timeout.
    pub async fn answer(&self, query: &[u8]) -> Option<Vec<u8>> {
        let q = dns::parse_question(query)?;
        Stats::inc(&self.stats.dns_queries);
        if self.block_aaaa && q.qtype == dns::TYPE_AAAA {
            return dns::nodata_response(query);
        }
        let key: Key = (q.name.clone(), q.qtype, q.qclass);
        if let Some(r) = self.cached(&key) {
            Stats::inc(&self.stats.dns_cache_hits);
            return Some(dns::with_id(&r, q.id));
        }
        // RFC 8484 §4.1: use id 0 on the wire for cache friendliness.
        match self.doh.exchange(&dns::with_id(query, 0)).await {
            Ok(resp) => {
                self.store(key, &resp);
                Some(dns::with_id(&resp, q.id))
            }
            Err(e) => {
                log::warn!("DoH failed for {}: {e}", q.name);
                Stats::inc(&self.stats.dns_failures);
                dns::servfail_response(query)
            }
        }
    }

    /// Resolves a hostname to addresses (A first, then AAAA) via DoH. Used by the prober.
    pub async fn lookup(&self, host: &str) -> Vec<std::net::IpAddr> {
        let mut out = Vec::new();
        for qtype in [dns::TYPE_A, dns::TYPE_AAAA] {
            if qtype == dns::TYPE_AAAA && (self.block_aaaa || !out.is_empty()) {
                break;
            }
            let q = dns::build_query(0, host, qtype);
            if let Some(resp) = self.answer(&q).await {
                out.extend(dns::addresses(&resp));
            }
        }
        out
    }
}
