//! Lock-free counters exposed to the UI.

use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default, Debug)]
pub struct Stats {
    pub tcp_total: AtomicU64,
    pub tcp_active: AtomicU64,
    pub udp_total: AtomicU64,
    pub udp_active: AtomicU64,
    pub desync_applied: AtomicU64,
    pub bypassed: AtomicU64,
    pub udp_desync_applied: AtomicU64,
    pub fake_sni_applied: AtomicU64,
    pub bytes_up: AtomicU64,
    pub bytes_down: AtomicU64,
    pub dns_queries: AtomicU64,
    pub dns_cache_hits: AtomicU64,
    pub dns_failures: AtomicU64,
    pub quic_blocked: AtomicU64,
    pub ipv6_blocked: AtomicU64,
    pub connect_failures: AtomicU64,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub struct StatsSnapshot {
    pub tcp_total: u64,
    pub tcp_active: u64,
    pub udp_total: u64,
    pub udp_active: u64,
    pub desync_applied: u64,
    pub bypassed: u64,
    pub udp_desync_applied: u64,
    pub fake_sni_applied: u64,
    pub bytes_up: u64,
    pub bytes_down: u64,
    pub dns_queries: u64,
    pub dns_cache_hits: u64,
    pub dns_failures: u64,
    pub quic_blocked: u64,
    pub ipv6_blocked: u64,
    pub connect_failures: u64,
}

impl Stats {
    pub fn inc(c: &AtomicU64) {
        c.fetch_add(1, Ordering::Relaxed);
    }
    pub fn dec(c: &AtomicU64) {
        c.fetch_sub(1, Ordering::Relaxed);
    }
    pub fn add(c: &AtomicU64, n: u64) {
        c.fetch_add(n, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> StatsSnapshot {
        let g = |c: &AtomicU64| c.load(Ordering::Relaxed);
        StatsSnapshot {
            tcp_total: g(&self.tcp_total),
            tcp_active: g(&self.tcp_active),
            udp_total: g(&self.udp_total),
            udp_active: g(&self.udp_active),
            desync_applied: g(&self.desync_applied),
            bypassed: g(&self.bypassed),
            udp_desync_applied: g(&self.udp_desync_applied),
            fake_sni_applied: g(&self.fake_sni_applied),
            bytes_up: g(&self.bytes_up),
            bytes_down: g(&self.bytes_down),
            dns_queries: g(&self.dns_queries),
            dns_cache_hits: g(&self.dns_cache_hits),
            dns_failures: g(&self.dns_failures),
            quic_blocked: g(&self.quic_blocked),
            ipv6_blocked: g(&self.ipv6_blocked),
            connect_failures: g(&self.connect_failures),
        }
    }
}

/// RAII guard that decrements an "active" counter when a session ends.
pub struct ActiveGuard<'a>(pub &'a AtomicU64);

impl<'a> ActiveGuard<'a> {
    pub fn new(total: &AtomicU64, active: &'a AtomicU64) -> Self {
        Stats::inc(total);
        Stats::inc(active);
        ActiveGuard(active)
    }
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        Stats::dec(self.0);
    }
}
