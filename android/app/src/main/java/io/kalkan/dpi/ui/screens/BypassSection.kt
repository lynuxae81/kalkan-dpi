package io.kalkan.dpi.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.kalkan.dpi.domain.BypassDomains

/** "Muaf alan adları": hosts relayed without desync. Free in every flavor. */
@Composable
fun BypassSection(vm: StrategiesViewModel, domains: Set<String>) {
    val ctx = LocalContext.current
    var input by rememberSaveable { mutableStateOf("") }
    var error by rememberSaveable { mutableStateOf(false) }

    fun submit() {
        if (input.isBlank()) return
        if (vm.addBypass(ctx, input)) {
            input = ""
            error = false
        } else {
            error = true
        }
    }

    Column(Modifier.padding(horizontal = 16.dp, vertical = 16.dp)) {
        SectionCard("Muaf alan adları") {
            Text(
                "Bu adreslere giden bağlantılar değiştirilmeden geçer. Alt alan adları da kapsanır " +
                    "(ör. gov.tr → www.turkiye.gov.tr).",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = input,
                    onValueChange = { input = it; error = false },
                    modifier = Modifier.weight(1f),
                    label = { Text("Alan adı") },
                    placeholder = { Text("ornek.com.tr") },
                    singleLine = true,
                    isError = error,
                    supportingText = if (error) ({ Text("Geçerli bir alan adı gir (ör. site.com)") }) else null,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { submit() }),
                )
                Button(onClick = { submit() }, enabled = input.isNotBlank()) { Text("Ekle") }
            }
            if (domains.isEmpty()) {
                Text("Liste boş: tüm bağlantılara strateji uygulanıyor.", style = MaterialTheme.typography.bodySmall)
            }
            domains.sorted().forEach { d ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(d, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                    IconButton(onClick = { vm.removeBypass(ctx, d) }) {
                        Icon(Icons.Filled.Close, contentDescription = "$d alan adını kaldır")
                    }
                }
            }
            if (domains != BypassDomains.DEFAULTS) {
                TextButton(onClick = { vm.resetBypass(ctx) }) { Text("Varsayılanlara dön") }
            }
        }
    }
}
