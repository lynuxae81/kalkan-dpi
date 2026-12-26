package io.kalkan.dpi.data

import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.DnsProvider
import io.kalkan.dpi.domain.StrategyProfile
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Builds the JSON documents understood by `dpi_core::config`. */
object EngineConfigFactory {
    const val MTU = 1500

    fun dnsJson(settings: AppSettings): JsonObject = buildJsonObject {
        val custom = settings.dnsProvider == DnsProvider.CUSTOM && settings.customDohUrl.startsWith("https://")
        put("provider", if (custom) "custom" else if (settings.dnsProvider == DnsProvider.CUSTOM) "cloudflare" else settings.dnsProvider.id)
        if (custom) put("custom_url", settings.customDohUrl)
        put("block_aaaa", settings.blockIpv6)
    }

    /** The profile plus the user options that apply to every profile. Also used by the finder. */
    fun strategyJson(settings: AppSettings, profile: StrategyProfile): JsonObject = buildJsonObject {
        profile.params.forEach { (k, v) -> put(k, v) }
        if (settings.fakeSni) {
            put("fake_sni", settings.fakeSniHost)
            put("fake_ttl", settings.fakeTtl)
        }
    }

    fun engineJson(settings: AppSettings, profile: StrategyProfile): String = buildJsonObject {
        put("strategy", strategyJson(settings, profile))
        put("dns", dnsJson(settings))
        put("block_ipv6", settings.blockIpv6)
        put("block_quic", settings.blockQuic)
        put("udp_fake", buildJsonObject {
            put("enabled", settings.udpDesync)
            put("ttl", settings.fakeTtl)
        })
        put("mtu", MTU)
        put("bypass_domains", buildJsonArray { settings.bypassDomains.sorted().forEach { add(JsonPrimitive(it)) } })
    }.toString()
}
