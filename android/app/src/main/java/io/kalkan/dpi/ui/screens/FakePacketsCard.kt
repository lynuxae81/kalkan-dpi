package io.kalkan.dpi.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.BypassDomains

/** "Sahte paketler": decoys that show the DPI another site name (TCP) or hide a UDP flow. */
@Composable
fun FakePacketsCard(vm: SettingsViewModel, s: AppSettings) {
    val ctx = LocalContext.current
    SectionCard("Sahte paketler (deneysel)") {
        SwitchRow(
            "Sahte SNI",
            "Gerçek bağlantıdan önce, engelsiz bir sitenin adını taşıyan sahte bir TLS paketi gönderir. Seçili stratejiyle birlikte çalışır.",
            s.fakeSni,
        ) { vm.setFakeSni(ctx, it) }
        SwitchRow(
            "UDP atlatma",
            "Sesli görüşme ve oyun bağlantılarının başına sahte paketler ekler. Sahte SNI da açıksa bu paketler aynı site adını taşır. " +
                "Ses ve oyunlar zaten çalışıyorsa kapalı bırak.",
            s.udpDesync,
        ) { vm.setUdpDesync(ctx, it) }

        if (s.fakeSni || s.udpDesync) {
            // Keyed on the stored values, so the fields follow them once they load or are saved.
            var host by rememberSaveable(s.fakeSniHost) { mutableStateOf(s.fakeSniHost) }
            var ttlText by rememberSaveable(s.fakeTtl) { mutableStateOf(s.fakeTtl.toString()) }
            val cleanHost = BypassDomains.normalize(host)
            val ttl = ttlText.toIntOrNull()?.takeIf { it in AppSettings.FAKE_TTL_RANGE }
            val range = AppSettings.FAKE_TTL_RANGE

            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = host,
                    onValueChange = { host = it },
                    modifier = Modifier.weight(1f),
                    label = { Text("SNI") },
                    singleLine = true,
                    enabled = s.fakeSni,
                    isError = cleanHost == null,
                    supportingText = { if (cleanHost == null) Text("Geçerli bir alan adı gir (ör. site.com)") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                )
                OutlinedTextField(
                    value = ttlText,
                    onValueChange = { ttlText = it },
                    modifier = Modifier.width(96.dp),
                    label = { Text("TTL") },
                    singleLine = true,
                    isError = ttl == null,
                    supportingText = { if (ttl == null) Text("${range.first}-${range.last}") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                )
            }
            Text(
                "TTL, sahte paketin kaç adım gideceğini belirler. İşe yaramıyorsa artır; siteler hiç açılmıyorsa azalt.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            TextButton(
                onClick = { if (cleanHost != null && ttl != null) vm.setFakeSniTarget(ctx, cleanHost, ttl) },
                enabled = cleanHost != null && ttl != null && (cleanHost != s.fakeSniHost || ttl != s.fakeTtl),
            ) { Text("Kaydet") }
        }
    }
}
