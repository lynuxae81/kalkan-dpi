package io.kalkan.dpi.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.kalkan.dpi.domain.DesyncMode
import io.kalkan.dpi.domain.StrategyForm

/** Creates or edits a user-made strategy. [initial] fills the form when the dialog opens. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun CustomStrategyDialog(
    title: String,
    initialName: String,
    initial: StrategyForm,
    onDismiss: () -> Unit,
    onSave: (String, StrategyForm) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf(initialName) }
    var mode by rememberSaveable { mutableStateOf(initial.mode) }
    var positions by rememberSaveable { mutableStateOf(initial.positions) }
    var tlsRecord by rememberSaveable { mutableStateOf(initial.tlsRecordSplit) }
    var ttl by rememberSaveable { mutableStateOf(initial.disorderTtl) }
    var delay by rememberSaveable { mutableStateOf(initial.delayMs) }
    var headerCase by rememberSaveable { mutableStateOf(initial.headerMixcase) }
    var domainCase by rememberSaveable { mutableStateOf(initial.domainMixcase) }
    var removeSpace by rememberSaveable { mutableStateOf(initial.removeSpace) }
    val form = StrategyForm(mode, positions, tlsRecord, ttl, delay, headerCase, domainCase, removeSpace)

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Field("Ad", name, valid = true, hint = null) { name = it }
                Text("Yöntem", style = MaterialTheme.typography.titleSmall)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    DesyncMode.entries.forEach { m ->
                        FilterChip(selected = mode == m, onClick = { mode = m }, label = { Text(m.label) })
                    }
                }
                if (mode != DesyncMode.NONE) {
                    Field("Kesim noktaları", positions, form.positionsValid, "Virgülle ayır: 1, sni, sni+2, sni_mid, sni_end") { positions = it }
                    Field("Parçalar arası bekleme (ms)", delay, form.delayValid, "0-${StrategyForm.MAX_DELAY_MS}", number = true) { delay = it }
                }
                if (mode.usesTtl) {
                    Field("Disorder TTL", ttl, form.ttlValid, "1-255; genelde 1-3", number = true) { ttl = it }
                }
                Field("TLS kaydını böl", tlsRecord, form.tlsRecordSplitValid, "Tek nokta (ör. sni+1); boşsa bölünmez") { tlsRecord = it }
                Text("Şifresiz HTTP", style = MaterialTheme.typography.titleSmall)
                SwitchRow("Host başlığını karışık harfle yaz", null, headerCase) { headerCase = it }
                SwitchRow("Site adını karışık harfle yaz", null, domainCase) { domainCase = it }
                SwitchRow("Host'tan sonraki boşluğu kaldır", null, removeSpace) { removeSpace = it }
                if (!form.doesSomething) {
                    Text(
                        "Bu ayarlarla paketler değişmeden gider. Bir yöntem, TLS bölme veya HTTP seçeneği seç.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onSave(name.trim(), form) }, enabled = name.isNotBlank() && form.valid) { Text("Kaydet") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Vazgeç") } },
    )
}

@Composable
private fun Field(label: String, value: String, valid: Boolean, hint: String?, number: Boolean = false, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = Modifier.fillMaxWidth(),
        label = { Text(label) },
        singleLine = true,
        isError = !valid,
        supportingText = hint?.let { { Text(it) } },
        keyboardOptions = if (number) KeyboardOptions(keyboardType = KeyboardType.Number) else KeyboardOptions.Default,
    )
}
