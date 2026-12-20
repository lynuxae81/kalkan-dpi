package io.kalkan.dpi.ui.screens

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class StrategiesViewModel(private val c: AppContainer) : ViewModel() {
    val catalog = c.strategies.catalog
    val settings = c.settings.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AppSettings())

    fun select(context: Context, id: String) = viewModelScope.launch {
        c.settings.setStrategy(id)
        VpnController.reloadIfRunning(context.applicationContext)
    }
}

@Composable
fun StrategiesScreen(vm: StrategiesViewModel, header: @Composable () -> Unit = {}) {
    val settings by vm.settings.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val grouped = vm.catalog.profiles.groupBy { it.category }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        item { header() }
        vm.catalog.categories.forEach { cat ->
            val profiles = grouped[cat.id].orEmpty()
            if (profiles.isEmpty()) return@forEach
            item(key = "h-${cat.id}") {
                Text(
                    cat.name,
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp),
                )
            }
            items(profiles, key = { it.id }) { p ->
                ListItem(
                    headlineContent = { Text(p.name) },
                    supportingContent = {
                        Column {
                            Text(p.description, style = MaterialTheme.typography.bodySmall)
                            Text(p.params.toString(), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.outline)
                        }
                    },
                    leadingContent = { RadioButton(selected = settings.selectedStrategyId == p.id, onClick = { vm.select(ctx, p.id) }) },
                    modifier = Modifier.clickable { vm.select(ctx, p.id) },
                )
            }
        }
    }
}
