package io.kalkan.dpi.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import io.kalkan.dpi.domain.AppFilterMode
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.DnsProvider
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

private val Context.dataStore: DataStore<Preferences> by preferencesDataStore(name = "settings")

class SettingsRepository(context: Context) {
    private val store = context.applicationContext.dataStore

    private object Keys {
        val strategy = stringPreferencesKey("strategy_id")
        val dnsProvider = stringPreferencesKey("dns_provider")
        val customDoh = stringPreferencesKey("custom_doh_url")
        val blockIpv6 = booleanPreferencesKey("block_ipv6")
        val blockQuic = booleanPreferencesKey("block_quic")
        val udpDesync = booleanPreferencesKey("udp_desync")
        val appFilter = stringPreferencesKey("app_filter_mode")
        val customApps = stringSetPreferencesKey("custom_apps")
        val autoMobile = booleanPreferencesKey("auto_start_mobile")
        val stopSsids = stringSetPreferencesKey("stop_ssids")
        val startOnBoot = booleanPreferencesKey("start_on_boot")
        val bypassDomains = stringSetPreferencesKey("bypass_domains")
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
            appFilterMode = p[Keys.appFilter]?.let { n -> AppFilterMode.entries.firstOrNull { it.name == n } } ?: d.appFilterMode,
            customApps = p[Keys.customApps] ?: d.customApps,
            autoStartOnMobile = p[Keys.autoMobile] ?: d.autoStartOnMobile,
            stopOnSsids = p[Keys.stopSsids] ?: d.stopOnSsids,
            startOnBoot = p[Keys.startOnBoot] ?: d.startOnBoot,
            // Absent key = defaults; an empty set means the user removed every entry.
            bypassDomains = p[Keys.bypassDomains] ?: d.bypassDomains,
        )
    }.distinctUntilChanged()

    suspend fun current(): AppSettings = settings.first()

    suspend fun setStrategy(id: String) = store.edit { it[Keys.strategy] = id }
    suspend fun setDnsProvider(p: DnsProvider) = store.edit { it[Keys.dnsProvider] = p.id }
    suspend fun setCustomDohUrl(url: String) = store.edit { it[Keys.customDoh] = url.trim() }
    suspend fun setBlockIpv6(v: Boolean) = store.edit { it[Keys.blockIpv6] = v }
    suspend fun setBlockQuic(v: Boolean) = store.edit { it[Keys.blockQuic] = v }
    suspend fun setUdpDesync(v: Boolean) = store.edit { it[Keys.udpDesync] = v }
    suspend fun setAppFilterMode(m: AppFilterMode) = store.edit { it[Keys.appFilter] = m.name }
    suspend fun setCustomApps(apps: Set<String>) = store.edit { it[Keys.customApps] = apps }
    suspend fun setAutoStartOnMobile(v: Boolean) = store.edit { it[Keys.autoMobile] = v }
    suspend fun setStopOnSsids(s: Set<String>) = store.edit { it[Keys.stopSsids] = s }
    suspend fun setStartOnBoot(v: Boolean) = store.edit { it[Keys.startOnBoot] = v }
    suspend fun setBypassDomains(s: Set<String>) = store.edit { it[Keys.bypassDomains] = s }
    suspend fun resetBypassDomains() = store.edit { it.remove(Keys.bypassDomains) }
}
