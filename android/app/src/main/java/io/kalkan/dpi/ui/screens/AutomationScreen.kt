package io.kalkan.dpi.ui.screens

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.net.VpnService
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.ProFeature
import io.kalkan.dpi.service.NetworkRules
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class AutomationViewModel(private val c: AppContainer) : ViewModel() {
    val entitlements = c.entitlements
    val settings = c.settings.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AppSettings())

    private fun changed(context: Context, block: suspend () -> Unit) = viewModelScope.launch {
        block()
        val s = c.settings.current()
        val app = context.applicationContext
        // Standby service applies the rules; it stops itself once automation is off and no tunnel runs.
        if (s.automationEnabled && entitlements.isUnlocked(ProFeature.SMART_NETWORK_TRIGGERS)) VpnController.startAutomation(app)
        else VpnController.refreshAutomationIfRunning(app)
    }

    fun setAutoMobile(context: Context, v: Boolean) = changed(context) { c.settings.setAutoStartOnMobile(v) }
    fun setStartOnBoot(v: Boolean) = viewModelScope.launch { c.settings.setStartOnBoot(v) }
    fun addSsid(context: Context, ssid: String) = changed(context) {
        val clean = ssid.trim().removeSurrounding("\"")
        if (clean.isNotEmpty()) c.settings.setStopOnSsids(c.settings.current().stopOnSsids + clean)
    }
    fun removeSsid(context: Context, ssid: String) = changed(context) {
        c.settings.setStopOnSsids(c.settings.current().stopOnSsids - ssid)
    }
}

private fun Context.has(p: String) = ContextCompat.checkSelfPermission(this, p) == PackageManager.PERMISSION_GRANTED

@Composable
fun AutomationScreen(vm: AutomationViewModel) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ProGate(vm.entitlements, ProFeature.SMART_NETWORK_TRIGGERS) { AutomationContent(vm) }
    }
}

@Composable
private fun AutomationContent(vm: AutomationViewModel) {
    val s by vm.settings.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    var permTick by remember { mutableIntStateOf(0) }
    var pending by remember { mutableStateOf<(() -> Unit)?>(null) }

    val vpnConsent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == Activity.RESULT_OK) pending?.invoke()
        pending = null
    }
    val bgLocation = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { permTick++ }
    val fgLocation = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { permTick++ }

    /** Automation must be able to open the tunnel later without UI, so VPN consent is collected now. */
    fun withVpnConsent(action: () -> Unit) {
        val intent = VpnService.prepare(ctx)
        if (intent == null) action() else { pending = action; vpnConsent.launch(intent) }
    }

    SectionCard("Mobil veri") {
        SwitchRow(
            "Mobil veride otomatik başlat",
            "Hücresel ağa geçildiğinde tünel kendiliğinden açılır.",
            s.autoStartOnMobile,
        ) { v -> if (v) withVpnConsent { vm.setAutoMobile(ctx, true) } else vm.setAutoMobile(ctx, false) }
        SwitchRow(
            "Cihaz açılışında başlat",
            "Yeniden başlatmadan sonra otomasyonu veya tüneli geri yükler.",
            s.startOnBoot,
        ) { v -> if (v) withVpnConsent { vm.setStartOnBoot(true) } else vm.setStartOnBoot(false) }
    }

    SectionCard("Güvenilir Wi‑Fi ağları") {
        Text(
            "Bu ağlardan birine bağlanınca tünel otomatik kapanır; ayrılınca kurallar yeniden uygulanır.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        // Re-read on every permission result.
        val fine = remember(permTick) { ctx.has(Manifest.permission.ACCESS_FINE_LOCATION) }
        val bg = remember(permTick) {
            Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || ctx.has(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
        }
        if (!fine) {
            Text(
                "Android, Wi‑Fi adını (SSID) yalnızca konum izni verilen uygulamalara gösterir. Konum hiçbir yere gönderilmez.",
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedButton(onClick = {
                fgLocation.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
            }) { Text("Konum iznini ver") }
        } else if (!bg && s.stopOnSsids.isNotEmpty()) {
            Text(
                "Uygulama kapalıyken de Wi‑Fi adını okuyabilmek için konum iznini “Her zaman izin ver” yap.",
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedButton(onClick = {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    // Android 11+ only allows granting this from the settings page.
                    ctx.startActivity(
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", ctx.packageName, null))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                    )
                } else {
                    bgLocation.launch(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
                }
            }) { Text("Arka plan konumuna izin ver") }
        }

        s.stopOnSsids.sorted().forEach { ssid ->
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(ssid, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                IconButton(onClick = { vm.removeSsid(ctx, ssid) }) { Icon(Icons.Filled.Close, contentDescription = "Kaldır") }
            }
        }

        if (fine) {
            Button(onClick = {
                val cur = NetworkRules.currentWifiSsid(ctx)
                if (cur != null) withVpnConsent { vm.addSsid(ctx, cur) }
                else android.widget.Toast.makeText(ctx, "Wi‑Fi adı okunamadı (Wi‑Fi ve konum açık mı?)", android.widget.Toast.LENGTH_SHORT).show()
            }) { Text("Bağlı olduğum Wi‑Fi'yi ekle") }
        }
        var manual by remember { mutableStateOf("") }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(manual, { manual = it }, Modifier.weight(1f), label = { Text("SSID") }, singleLine = true)
            OutlinedButton(onClick = {
                val v = manual
                withVpnConsent { vm.addSsid(ctx, v) }
                manual = ""
            }, enabled = manual.isNotBlank()) { Text("Ekle") }
        }
    }

    SectionCard("Pil") {
        Text(
            "Otomasyon, ağ değişimlerini sistemin geri çağrılarıyla dinler (sürekli tarama yok). " +
                "Bekleme modunda tünel kapalıdır ve yalnızca küçük bir bildirim görünür.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
