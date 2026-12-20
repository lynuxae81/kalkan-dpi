package io.kalkan.dpi.ui.screens

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.data.InstalledApp
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.service.AppFilter
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class AppPickerViewModel(private val c: AppContainer) : ViewModel() {
    val apps = MutableStateFlow<List<InstalledApp>?>(null)
    val settings = c.settings.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), AppSettings())
    val repo = c.installedApps

    init {
        viewModelScope.launch { apps.value = c.installedApps.launchableApps() }
    }

    fun toggle(ctx: Context, pkg: String) = viewModelScope.launch {
        val cur = c.settings.current().customApps
        c.settings.setCustomApps(if (pkg in cur) cur - pkg else cur + pkg)
        VpnController.reloadIfRunning(ctx.applicationContext)
    }

    /** Pre-fills the custom list with the "communication & browsers" preset. */
    fun addPreset(ctx: Context) = viewModelScope.launch {
        c.settings.setCustomApps(c.settings.current().customApps + AppFilter.communicationAndBrowsers(ctx))
        VpnController.reloadIfRunning(ctx.applicationContext)
    }
}

@Composable
fun AppPickerScreen(vm: AppPickerViewModel) {
    val apps by vm.apps.collectAsStateWithLifecycle()
    val settings by vm.settings.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    var query by remember { mutableStateOf("") }
    var showSystem by remember { mutableStateOf(false) }

    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            label = { Text("Ara") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        )
        Row(Modifier.padding(horizontal = 16.dp)) {
            FilterChip(selected = showSystem, onClick = { showSystem = !showSystem }, label = { Text("Sistem uygulamaları") })
            Box(Modifier.padding(start = 8.dp)) {
                FilterChip(selected = false, onClick = { vm.addPreset(ctx) }, label = { Text("+ İletişim & tarayıcılar") })
            }
        }
        val list = apps
        if (list == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            return@Column
        }
        val q = query.trim().lowercase()
        val filtered = list.filter {
            (showSystem || !it.isSystem || it.packageName in settings.customApps) &&
                (q.isEmpty() || it.label.lowercase().contains(q) || it.packageName.contains(q))
        }
        LazyColumn(Modifier.fillMaxSize()) {
            items(filtered, key = { it.packageName }) { app ->
                val checked = app.packageName in settings.customApps
                ListItem(
                    headlineContent = { Text(app.label) },
                    supportingContent = { Text(app.packageName) },
                    leadingContent = { AppIcon(vm, app.packageName) },
                    trailingContent = { Checkbox(checked = checked, onCheckedChange = { vm.toggle(ctx, app.packageName) }) },
                    modifier = Modifier.clickable { vm.toggle(ctx, app.packageName) },
                )
            }
        }
    }
}

@Composable
private fun AppIcon(vm: AppPickerViewModel, pkg: String) {
    val bmp by produceState<android.graphics.Bitmap?>(null, pkg) { value = vm.repo.icon(pkg, 96) }
    Box(Modifier.size(40.dp)) {
        bmp?.let { Image(it.asImageBitmap(), contentDescription = null, modifier = Modifier.size(40.dp)) }
    }
}
