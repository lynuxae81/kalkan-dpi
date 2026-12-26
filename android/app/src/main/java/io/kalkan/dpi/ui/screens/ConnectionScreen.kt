package io.kalkan.dpi.ui.screens

import android.app.Activity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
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
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.VpnState
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn

class ConnectionViewModel(private val c: AppContainer) : ViewModel() {
    val state = VpnController.state
    val stats = VpnController.stats
    val settings = c.settings.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AppSettings())
    fun profileName(settings: AppSettings) = c.strategies.selected(settings).name
}

/** Requests the VPN consent dialog if needed, then connects. */
@Composable
fun rememberConnectAction(): () -> Unit {
    val ctx = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == Activity.RESULT_OK) VpnController.connect(ctx)
    }
    return remember(ctx, launcher) {
        {
            val prepare = android.net.VpnService.prepare(ctx)
            if (prepare == null) VpnController.connect(ctx) else launcher.launch(prepare)
        }
    }
}

@Composable
fun ConnectionScreen(vm: ConnectionViewModel) {
    val state by vm.state.collectAsStateWithLifecycle()
    val stats by vm.stats.collectAsStateWithLifecycle()
    val settings by vm.settings.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val connect = rememberConnectAction()
    val on = state is VpnState.Connected || state is VpnState.Connecting
    val color by animateColorAsState(if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant, label = "btn")

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.padding(top = 24.dp), contentAlignment = Alignment.Center) {
            FilledIconButton(
                onClick = { if (VpnController.isActive) VpnController.disconnect(ctx) else connect() },
                modifier = Modifier.size(168.dp),
                shape = CircleShape,
                colors = IconButtonDefaults.filledIconButtonColors(containerColor = color),
            ) {
                Icon(Icons.Filled.PowerSettingsNew, contentDescription = if (on) "Bağlantıyı kes" else "Bağlan", modifier = Modifier.size(72.dp))
            }
        }
        Text(statusTitle(state), style = MaterialTheme.typography.headlineSmall)
        StatusSubtitle(state)

        SectionCard("Aktif strateji") {
            Text(vm.profileName(settings), style = MaterialTheme.typography.bodyLarge)
            Text(
                "DNS: ${settings.dnsProvider.label} · ${settings.appFilterMode.label}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (state is VpnState.Connected) {
            SectionCard("Canlı istatistikler") {
                StatRow("Yükleme / İndirme", "${formatBytes(stats.bytes_up)} / ${formatBytes(stats.bytes_down)}")
                StatRow("TCP bağlantı (aktif / toplam)", "${stats.tcp_active} / ${stats.tcp_total}")
                StatRow("Desync uygulanan", "${stats.desync_applied}")
                StatRow("Muaf geçen", "${stats.bypassed}")
                if (stats.fake_sni_applied > 0) StatRow("Sahte SNI gönderilen", "${stats.fake_sni_applied}")
                if (stats.udp_desync_applied > 0) StatRow("UDP atlatma uygulanan", "${stats.udp_desync_applied}")
                StatRow("DNS sorgu (önbellek)", "${stats.dns_queries} (${stats.dns_cache_hits})")
                if (stats.dns_failures > 0) StatRow("DoH hatası", "${stats.dns_failures}")
                StatRow("Engellenen QUIC / IPv6", "${stats.quic_blocked} / ${stats.ipv6_blocked}")
            }
        }
    }
}

@Composable
private fun StatusSubtitle(state: VpnState) {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    if (state is VpnState.Connected) {
        LaunchedEffect(state) { while (true) { now = System.currentTimeMillis(); delay(1000) } }
        val s = (now - state.since).coerceAtLeast(0) / 1000
        Text("Süre %02d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60), color = MaterialTheme.colorScheme.onSurfaceVariant)
    } else if (state is VpnState.Error) {
        Text(state.message, color = MaterialTheme.colorScheme.error)
    } else if (state is VpnState.Standby) {
        Text(state.reason, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun StatRow(label: String, value: String) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, style = MaterialTheme.typography.bodyMedium)
        Text(value, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.primary)
    }
}

private fun statusTitle(s: VpnState) = when (s) {
    VpnState.Disconnected -> "Bağlı değil"
    VpnState.Connecting -> "Bağlanıyor…"
    is VpnState.Connected -> "Korunuyor"
    is VpnState.Standby -> "Beklemede"
    is VpnState.Error -> "Hata"
}
