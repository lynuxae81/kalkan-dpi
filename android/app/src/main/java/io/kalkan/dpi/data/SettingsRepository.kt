package io.kalkan.dpi.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import io.kalkan.dpi.domain.AppFilterMode
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.DnsProvider
import io.kalkan.dpi.domain.StrategyProfile
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

private val Context.dataStore: DataStore<Preferences> by preferencesDataStore(name = "settings")

class SettingsRepository(context: Context) {
    private val store = context.applicationContext.dataStore
    private val json = Json { ignoreUnknownKeys = true }
    private val strategyList = ListSerializer(StrategyProfile.serializer())

    private object Keys {
        val strategy = stringPreferencesKey("strategy_id")
        val dnsProvider = stringPreferencesKey("dns_provider")
        val customDoh = stringPreferencesKey("custom_doh_url")
        val blockIpv6 = booleanPreferencesKey("block_ipv6")
        val blockQuic = booleanPreferencesKey("block_quic")
        val udpDesync = booleanPreferencesKey("udp_desync")
        val fakeSni = booleanPreferencesKey("fake_sni")
        val fakeSniHost = stringPreferencesKey("fake_sni_host")
        val fakeTtl = intPreferencesKey("fake_ttl")
        val appFilter = stringPreferencesKey("app_filter_mode")
        val customApps = stringSetPreferencesKey("custom_apps")
        val autoMobile = booleanPreferencesKey("auto_start_mobile")
        val stopSsids = stringSetPreferencesKey("stop_ssids")
        val startOnBoot = booleanPreferencesKey("start_on_boot")
        val bypassDomains = stringSetPreferencesKey("bypass_domains")
        val customStrategies = stringPreferencesKey("custom_strategies")
    }

    val settings: Flow<AppSettings> = store.data.map { p ->
        val d = AppSettings()
        AppSettings(
            selectedStrategyId = p[Keys.strategy] ?: d.selectedStrategyId,
            dnsProvider = p[Keys.dnsProvider]?.let { id -> DnsProvider.entries.firstOrNull { it.id == id } } ?: d.dnsProvider,
            customDohUrl = p[Keys.customDoh] ?: d.customDohUrl,
            blockIpv6 = p[Keys.blockIpv6] ?: d.blockIpv6,
            blockQuic = p[Keys.blockQuic] ?: d.blockQuic,
            udpDesync = p[Keys.udpDesync] ?: d.udpDesync,
            fakeSni = p[Keys.fakeSni] ?: d.fakeSni,
            fakeSniHost = p[Keys.fakeSniHost] ?: d.fakeSniHost,
            fakeTtl = p[Keys.fakeTtl] ?: d.fakeTtl,
            appFilterMode = p[Keys.appFilter]?.let { n -> AppFilterMode.entries.firstOrNull { it.name == n } } ?: d.appFilterMode,
            customApps = p[Keys.customApps] ?: d.customApps,
            autoStartOnMobile = p[Keys.autoMobile] ?: d.autoStartOnMobile,
            stopOnSsids = p[Keys.stopSsids] ?: d.stopOnSsids,
            startOnBoot = p[Keys.startOnBoot] ?: d.startOnBoot,
            // Absent key = defaults; an empty set means the user removed every entry.
            bypassDomains = p[Keys.bypassDomains] ?: d.bypassDomains,
            customStrategies = decodeStrategies(p[Keys.customStrategies]),
        )
    }.distinctUntilChanged()

    suspend fun current(): AppSettings = settings.first()

    suspend fun setStrategy(id: String) = store.edit { it[Keys.strategy] = id }
    suspend fun setDnsProvider(p: DnsProvider) = store.edit { it[Keys.dnsProvider] = p.id }
    suspend fun setCustomDohUrl(url: String) = store.edit { it[Keys.customDoh] = url.trim() }
    suspend fun setBlockIpv6(v: Boolean) = store.edit { it[Keys.blockIpv6] = v }
    suspend fun setBlockQuic(v: Boolean) = store.edit { it[Keys.blockQuic] = v }
    suspend fun setUdpDesync(v: Boolean) = store.edit { it[Keys.udpDesync] = v }
    suspend fun setFakeSni(v: Boolean) = store.edit { it[Keys.fakeSni] = v }
    suspend fun setFakeSniTarget(host: String, ttl: Int) = store.edit {
        it[Keys.fakeSniHost] = host
        it[Keys.fakeTtl] = ttl
    }
    suspend fun setAppFilterMode(m: AppFilterMode) = store.edit { it[Keys.appFilter] = m.name }
    suspend fun setCustomApps(apps: Set<String>) = store.edit { it[Keys.customApps] = apps }
    suspend fun setAutoStartOnMobile(v: Boolean) = store.edit { it[Keys.autoMobile] = v }
    suspend fun setStopOnSsids(s: Set<String>) = store.edit { it[Keys.stopSsids] = s }
    suspend fun setStartOnBoot(v: Boolean) = store.edit { it[Keys.startOnBoot] = v }
    suspend fun setBypassDomains(s: Set<String>) = store.edit { it[Keys.bypassDomains] = s }
    suspend fun resetBypassDomains() = store.edit { it.remove(Keys.bypassDomains) }

    /** Adds [profile], or replaces the one with the same id. */
    suspend fun saveCustomStrategy(profile: StrategyProfile) = store.edit { p ->
        val cur = decodeStrategies(p[Keys.customStrategies])
        val next = if (cur.any { it.id == profile.id }) cur.map { if (it.id == profile.id) profile else it } else cur + profile
        p[Keys.customStrategies] = json.encodeToString(strategyList, next)
    }

    /** Deleting the selected profile goes back to the default one. */
    suspend fun deleteCustomStrategy(id: String) = store.edit { p ->
        p[Keys.customStrategies] = json.encodeToString(strategyList, decodeStrategies(p[Keys.customStrategies]).filterNot { it.id == id })
        if (p[Keys.strategy] == id) p.remove(Keys.strategy)
    }

    private fun decodeStrategies(raw: String?): List<StrategyProfile> =
        raw?.let { runCatching { json.decodeFromString(strategyList, it) }.getOrNull() }.orEmpty()
}
