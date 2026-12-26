package io.kalkan.dpi.ui.screens

import android.content.Context
import android.content.Intent
import android.provider.Settings
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.BuildConfig
import io.kalkan.dpi.core.NativeCore
import io.kalkan.dpi.domain.AppFilterMode
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.DnsProvider
import io.kalkan.dpi.flavor.FlavorSupportSection
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class SettingsViewModel(val c: AppContainer) : ViewModel() {
    val settings = c.settings.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AppSettings())

    /** Persists a change, then restarts the tunnel so the engine picks it up. */
    private fun change(ctx: Context, block: suspend () -> Unit) = viewModelScope.launch {
        block()
        VpnController.reloadIfRunning(ctx.applicationContext)
    }

    fun setDns(ctx: Context, p: DnsProvider) = change(ctx) { c.settings.setDnsProvider(p) }
    fun setCustomDoh(ctx: Context, url: String) = change(ctx) { c.settings.setCustomDohUrl(url) }
    fun setBlockIpv6(ctx: Context, v: Boolean) = change(ctx) { c.settings.setBlockIpv6(v) }
    fun setBlockQuic(ctx: Context, v: Boolean) = change(ctx) { c.settings.setBlockQuic(v) }
    fun setUdpDesync(ctx: Context, v: Boolean) = change(ctx) { c.settings.setUdpDesync(v) }
    fun setFilter(ctx: Context, m: AppFilterMode) = change(ctx) { c.settings.setAppFilterMode(m) }
}

@Composable
fun SettingsScreen(vm: SettingsViewModel, onOpenAppPicker: () -> Unit) {
    val s by vm.settings.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        SectionCard("Şifreli DNS (DoH)") {
            Text(
                "Uygulamaların DNS sorguları tünelde yakalanır ve Rust çekirdeği içinde HTTPS üzerinden çözülür. " +
                    "Android'in \"Özel DNS\" ayarına gerek yoktur.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            DnsProvider.entries.forEach { p ->
                Row(Modifier.fillMaxWidth().clickable { vm.setDns(ctx, p) }, verticalAlignment = Alignment.CenterVertically) {
                    RadioButton(selected = s.dnsProvider == p, onClick = { vm.setDns(ctx, p) })
                    Text(p.label)
                }
            }
            if (s.dnsProvider == DnsProvider.CUSTOM) {
                var url by remember { mutableStateOf(s.customDohUrl) }
                LaunchedEffect(s.customDohUrl) { if (url.isEmpty()) url = s.customDohUrl }
                val valid = url.startsWith("https://") && url.length > 10
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it },
                    label = { Text("https://sunucu/dns-query") },
                    singleLine = true,
                    isError = url.isNotEmpty() && !valid,
                    supportingText = { if (url.isNotEmpty() && !valid) Text("https:// ile başlamalı") },
                    modifier = Modifier.fillMaxWidth(),
                )
                TextButton(onClick = { vm.setCustomDoh(ctx, url) }, enabled = valid) { Text("Kaydet") }
            }
        }

        SectionCard("Ağ") {
            SwitchRow(
                "IPv6 sızıntı koruması",
                "Tüm IPv6 trafiği tünele alınır; açıksa IPv6 bağlantıları reddedilir ve AAAA sorguları boş döner (uygulamalar IPv4'e düşer).",
                s.blockIpv6,
            ) { vm.setBlockIpv6(ctx, it) }
            SwitchRow(
                "QUIC'i engelle (UDP/443)",
                "Tarayıcıları DPI atlatmanın uygulandığı TCP/TLS'e yönlendirir. Önerilir.",
                s.blockQuic,
            ) { vm.setBlockQuic(ctx, it) }
            SwitchRow(
                "UDP atlatma (deneysel)",
                "Sesli görüşme ve oyun bağlantılarının başına sahte paketler ekler. Bunlar zaten çalışıyorsa kapalı bırak.",
                s.udpDesync,
            ) { vm.setUdpDesync(ctx, it) }
        }

        SectionCard("Uygulama filtreleri") {
            AppFilterMode.entries.forEach { m ->
                Row(Modifier.fillMaxWidth().clickable { vm.setFilter(ctx, m) }, verticalAlignment = Alignment.CenterVertically) {
                    RadioButton(selected = s.appFilterMode == m, onClick = { vm.setFilter(ctx, m) })
                    Column {
                        Text(m.label)
                        Text(m.description, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
            if (s.appFilterMode == AppFilterMode.CUSTOM) {
                OutlinedButton(onClick = onOpenAppPicker) { Text("Uygulamaları seç (${s.customApps.size})") }
            }
        }

        SectionCard("Pil") {
            Text(
                "Samsung cihazlarda (ör. Galaxy A25) arka planda kapanmaması için Kalkan'ı pil optimizasyonundan çıkarın: " +
                    "Ayarlar › Pil › Arka plan kullanım sınırları › Hiç uyumayan uygulamalar.",
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedButton(onClick = {
                runCatching { ctx.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }
            }) { Text("Pil optimizasyonu ayarları") }
        }

        FlavorSupportSection()

        SectionCard("Hakkında") {
            Text("Kalkan DPI ${BuildConfig.VERSION_NAME} (${BuildConfig.FLAVOR})")
            Text(
                "Rust çekirdeği ${runCatching { NativeCore.nativeVersion() }.getOrDefault("?")} · Harici araç yok, uzak sunucu yok: " +
                    "tüm paket işleme cihazda yapılır.",
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}
