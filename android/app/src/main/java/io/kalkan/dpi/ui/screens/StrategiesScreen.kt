package io.kalkan.dpi.ui.screens

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.BypassDomains
import io.kalkan.dpi.domain.StrategyForm
import io.kalkan.dpi.domain.StrategyProfile
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.util.UUID

class StrategiesViewModel(private val c: AppContainer) : ViewModel() {
    val catalog = c.strategies.catalog
    val settings = c.settings.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AppSettings())

    fun select(context: Context, id: String) = viewModelScope.launch {
        c.settings.setStrategy(id)
        VpnController.reloadIfRunning(context.applicationContext)
    }

    /** Form for a new strategy, filled from the one in use. */
    fun newForm(): StrategyForm = StrategyForm.from(c.strategies.selected(settings.value).params)

    /** Saves a user-made strategy and selects it. [id] is null for a new one. */
    fun saveCustom(context: Context, id: String?, name: String, form: StrategyForm) = viewModelScope.launch {
        val profile = StrategyProfile(id ?: "custom-${UUID.randomUUID()}", name, StrategyForm.CATEGORY, params = form.toParams())
        c.settings.saveCustomStrategy(profile)
        c.settings.setStrategy(profile.id)
        VpnController.reloadIfRunning(context.applicationContext)
    }

    fun deleteCustom(context: Context, id: String) = viewModelScope.launch {
        val inUse = c.settings.current().selectedStrategyId == id
        c.settings.deleteCustomStrategy(id)
        if (inUse) VpnController.reloadIfRunning(context.applicationContext)
    }

    /// Adds a bypass domain; returns false when the input is not a valid domain name.
    fun addBypass(context: Context, input: String): Boolean {
        val d = BypassDomains.normalize(input) ?: return false
        updateBypass(context) { it + d }
        return true
    }

    fun removeBypass(context: Context, domain: String) = updateBypass(context) { it - domain }

    fun resetBypass(context: Context) = viewModelScope.launch {
        c.settings.resetBypassDomains()
        VpnController.reloadIfRunning(context.applicationContext)
    }

    private fun updateBypass(context: Context, change: (Set<String>) -> Set<String>) = viewModelScope.launch {
        val cur = c.settings.current().bypassDomains
        val next = change(cur)
        if (next != cur) {
            c.settings.setBypassDomains(next)
            VpnController.reloadIfRunning(context.applicationContext)
        }
    }
}

@Composable
fun StrategiesScreen(vm: StrategiesViewModel, header: @Composable () -> Unit = {}) {
    val settings by vm.settings.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val grouped = vm.catalog.profiles.groupBy { it.category }
    // Id of the strategy being edited, NEW for a new one, null when the dialog is closed.
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    editing?.let { id ->
        val existing = settings.customStrategies.firstOrNull { it.id == id }
        CustomStrategyDialog(
            title = if (id == NEW) "Yeni strateji" else "Stratejiyi düzenle",
            initialName = existing?.name.orEmpty(),
            initial = existing?.let { StrategyForm.from(it.params) } ?: vm.newForm(),
            onDismiss = { editing = null },
            onSave = { name, form ->
                vm.saveCustom(ctx, id.takeIf { it != NEW }, name, form)
                editing = null
            },
        )
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        item { header() }
        item(key = "h-custom") { CategoryTitle("Kendi stratejilerim") }
        items(settings.customStrategies, key = { it.id }) { p ->
            ProfileRow(p, settings.selectedStrategyId == p.id, onSelect = { vm.select(ctx, p.id) }) {
                Row {
                    IconButton(onClick = { editing = p.id }) { Icon(Icons.Filled.Edit, contentDescription = "${p.name} stratejisini düzenle") }
                    IconButton(onClick = { vm.deleteCustom(ctx, p.id) }) { Icon(Icons.Filled.Close, contentDescription = "${p.name} stratejisini sil") }
                }
            }
        }
        item(key = "new-custom") {
            OutlinedButton(onClick = { editing = NEW }, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) { Text("Yeni strateji oluştur") }
        }
        vm.catalog.categories.forEach { cat ->
            val profiles = grouped[cat.id].orEmpty()
            if (profiles.isEmpty()) return@forEach
            item(key = "h-${cat.id}") { CategoryTitle(cat.name) }
            items(profiles, key = { it.id }) { p ->
                ProfileRow(p, settings.selectedStrategyId == p.id, onSelect = { vm.select(ctx, p.id) })
            }
        }
        item(key = "bypass") { BypassSection(vm, settings.bypassDomains) }
    }
}

private const val NEW = "new"

@Composable
private fun CategoryTitle(name: String) {
    Text(
        name,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp),
    )
}

@Composable
private fun ProfileRow(p: StrategyProfile, selected: Boolean, onSelect: () -> Unit, trailing: @Composable (() -> Unit)? = null) {
    ListItem(
        headlineContent = { Text(p.name) },
        supportingContent = {
            Column {
                if (p.description.isNotEmpty()) Text(p.description, style = MaterialTheme.typography.bodySmall)
                Text(p.params.toString(), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.outline)
            }
        },
        leadingContent = { RadioButton(selected = selected, onClick = onSelect) },
        trailingContent = trailing,
        modifier = Modifier.clickable(onClick = onSelect),
    )
}
