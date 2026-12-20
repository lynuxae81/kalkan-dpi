package io.kalkan.dpi.ui.screens

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import io.kalkan.dpi.AppContainer
import io.kalkan.dpi.domain.ProFeature
import io.kalkan.dpi.domain.finder.FinderProgress
import io.kalkan.dpi.domain.finder.FinderResult
import io.kalkan.dpi.domain.finder.StrategyFinder
import io.kalkan.dpi.service.VpnController
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

class FinderViewModel(private val c: AppContainer) : ViewModel() {
    val entitlements = c.entitlements
    private val finder = StrategyFinder()
    private val _progress = MutableStateFlow<FinderProgress?>(null)
    val progress = _progress.asStateFlow()
    private var job: Job? = null

    val running: Boolean get() = job?.isActive == true

    fun start() {
        if (running) return
        job = viewModelScope.launch {
            val settings = c.settings.current()
            finder.run(c.strategies.catalog, settings).collect { _progress.value = it }
        }
    }

    fun cancel() {
        job?.cancel()
        _progress.value = _progress.value?.copy(finished = true, current = null)
    }

    fun apply(context: Context, result: FinderResult) = viewModelScope.launch {
        c.settings.setStrategy(result.profile.id)
        VpnController.reloadIfRunning(context.applicationContext)
    }
}

@Composable
fun FinderSection(vm: FinderViewModel) {
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        ProGate(vm.entitlements, ProFeature.AUTO_STRATEGY_FINDER) { FinderCard(vm) }
    }
}

@Composable
private fun FinderCard(vm: FinderViewModel) {
    val p by vm.progress.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val active = p != null && !p!!.finished
    SectionCard("Otomatik Strateji Bulucu") {
        Text(
            "Her profil, hedef sunuculara gerçek TLS el sıkışmasıyla denenir; en çok hedefe en hızlı ulaşan öne çıkar. " +
                "Tünel açıkken de çalışır (testler tünelin dışından yapılır).",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        val prog = p
        if (prog != null) {
            LinearProgressIndicator(
                progress = { if (prog.total == 0) 0f else prog.done.toFloat() / prog.total },
                modifier = Modifier.fillMaxWidth(),
            )
            Text(
                if (active) "Test ediliyor (${prog.done}/${prog.total}): ${prog.current?.name ?: "…"}"
                else "Tamamlandı: ${prog.done}/${prog.total} profil",
                style = MaterialTheme.typography.labelMedium,
            )
            prog.ranked.take(5).forEach { r -> ResultRow(r) }
            val best = prog.best
            if (best != null) {
                Button(onClick = { vm.apply(ctx, best) }, modifier = Modifier.fillMaxWidth(), enabled = !active || prog.done > 0) {
                    Text("En iyisini uygula: ${best.profile.name}")
                }
            } else if (prog.finished) {
                Text(
                    "Hiçbir profil hedeflere ulaşamadı. Ağ bağlantını ve DoH sağlayıcını kontrol et.",
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (active) {
                OutlinedButton(onClick = vm::cancel) { Text("Durdur") }
            } else {
                Button(onClick = vm::start) { Text(if (p == null) "Taramayı başlat" else "Yeniden tara") }
            }
        }
    }
}

@Composable
private fun ResultRow(r: FinderResult) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(r.profile.name, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        val rep = r.report
        Text(
            when {
                rep.error != null -> "hata"
                else -> "${rep.success}/${rep.total}" + (rep.avg_latency_ms?.let { " · $it ms" } ?: "")
            },
            style = MaterialTheme.typography.labelMedium,
            color = if (r.ok) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error,
        )
    }
}
