package io.kalkan.dpi.domain

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

/** `assets/strategies.json` — params are passed verbatim to the Rust engine. */
@Serializable
data class StrategyCatalog(
    val version: Int = 1,
    val targets: List<String>,
    val categories: List<StrategyCategory>,
    val profiles: List<StrategyProfile>,
)

@Serializable
data class StrategyCategory(val id: String, val name: String)

@Serializable
data class StrategyProfile(
    val id: String,
    val name: String,
    val category: String,
    val description: String = "",
    val params: JsonObject,
)

enum class DnsProvider(val id: String, val label: String) {
    CLOUDFLARE("cloudflare", "Cloudflare (1.1.1.1)"),
    GOOGLE("google", "Google (8.8.8.8)"),
    QUAD9("quad9", "Quad9 (9.9.9.9)"),
    ADGUARD("adguard", "AdGuard"),
    CUSTOM("custom", "Özel DoH adresi"),
}

enum class AppFilterMode(val label: String, val description: String) {
    ALL("Tüm Uygulamalar", "Kalkan hariç tüm uygulamalar tünelden geçer"),
    COMM_BROWSERS("Sadece İletişim & Tarayıcılar", "Discord, mesajlaşma uygulamaları ve yüklü tarayıcılar"),
    CUSTOM("Özel Liste", "Yalnızca seçtiğin uygulamalar"),
}

data class AppSettings(
    val selectedStrategyId: String = DEFAULT_STRATEGY_ID,
    val dnsProvider: DnsProvider = DnsProvider.CLOUDFLARE,
    val customDohUrl: String = "",
    val blockIpv6: Boolean = false,
    val blockQuic: Boolean = true,
    /** Send low-TTL decoy datagrams ahead of each UDP flow. */
    val udpDesync: Boolean = false,
    /** Send a decoy ClientHello for [fakeSniHost] ahead of the real one. */
    val fakeSni: Boolean = false,
    val fakeSniHost: String = DEFAULT_FAKE_SNI,
    /** TTL of the TCP and UDP decoys. */
    val fakeTtl: Int = DEFAULT_FAKE_TTL,
    val appFilterMode: AppFilterMode = AppFilterMode.ALL,
    val customApps: Set<String> = emptySet(),
    val autoStartOnMobile: Boolean = false,
    val stopOnSsids: Set<String> = emptySet(),
    val startOnBoot: Boolean = false,
    /** Hosts relayed without desync; see [BypassDomains]. */
    val bypassDomains: Set<String> = BypassDomains.DEFAULTS,
    /** Profiles made by the user; the finder tests them too. */
    val customStrategies: List<StrategyProfile> = emptyList(),
) {
    val automationEnabled: Boolean get() = autoStartOnMobile || stopOnSsids.isNotEmpty()

    companion object {
        const val DEFAULT_STRATEGY_ID = "gen-tlsrec-split-sni"
        const val DEFAULT_FAKE_SNI = "www.google.com"
        const val DEFAULT_FAKE_TTL = 5
        val FAKE_TTL_RANGE = 1..20
    }
}

/** Mirrors `dpi_core::stats::StatsSnapshot`. */
@Serializable
data class EngineStats(
    val tcp_total: Long = 0,
    val tcp_active: Long = 0,
    val udp_total: Long = 0,
    val udp_active: Long = 0,
    val desync_applied: Long = 0,
    val bytes_up: Long = 0,
    val bytes_down: Long = 0,
    val dns_queries: Long = 0,
    val dns_cache_hits: Long = 0,
    val dns_failures: Long = 0,
    val quic_blocked: Long = 0,
    val ipv6_blocked: Long = 0,
    val connect_failures: Long = 0,
    val bypassed: Long = 0,
    val udp_desync_applied: Long = 0,
    val fake_sni_applied: Long = 0,
)

sealed interface VpnState {
    data object Disconnected : VpnState
    data object Connecting : VpnState
    data class Connected(val strategyName: String, val since: Long) : VpnState
    /** Service alive for automation rules but tunnel down (e.g. on a trusted Wi-Fi). */
    data class Standby(val reason: String) : VpnState
    data class Error(val message: String) : VpnState
}
