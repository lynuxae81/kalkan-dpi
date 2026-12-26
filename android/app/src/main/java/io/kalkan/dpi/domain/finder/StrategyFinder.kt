package io.kalkan.dpi.domain.finder

import io.kalkan.dpi.core.NativeCore
import io.kalkan.dpi.data.EngineConfigFactory
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.StrategyCatalog
import io.kalkan.dpi.domain.StrategyProfile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

@Serializable
data class TargetResult(
    val host: String,
    val ok: Boolean,
    val latency_ms: Long? = null,
    val ip: String? = null,
    val error: String? = null,
)

@Serializable
data class ProbeReport(
    val results: List<TargetResult> = emptyList(),
    val success: Int = 0,
    val total: Int = 0,
    val avg_latency_ms: Long? = null,
    val error: String? = null,
)

data class FinderResult(val profile: StrategyProfile, val report: ProbeReport) {
    val score: Int get() = report.success
    val ok: Boolean get() = report.success > 0
}

data class FinderProgress(
    val done: Int,
    val total: Int,
    val current: StrategyProfile?,
    /** Results ranked best first: most targets reached, then lowest average latency. */
    val ranked: List<FinderResult>,
    val finished: Boolean,
) {
    val best: FinderResult? get() = ranked.firstOrNull { it.ok }
}

/**
 * Auto Strategy Finder: runs a real TLS handshake (ClientHello sent through the desync engine)
 * against every target for every profile, via the Rust prober. Names are resolved over DoH so
 * DNS poisoning does not skew results.
 */
class StrategyFinder(private val json: Json = Json { ignoreUnknownKeys = true }) {

    fun run(catalog: StrategyCatalog, settings: AppSettings, timeoutMs: Int = 6000): Flow<FinderProgress> = flow {
        val profiles = settings.customStrategies + catalog.profiles
        val hosts = JsonArray(catalog.targets.map { JsonPrimitive(it) }).toString()
        val dns = EngineConfigFactory.dnsJson(settings).toString()
        val results = mutableListOf<FinderResult>()
        emit(FinderProgress(0, profiles.size, profiles.firstOrNull(), emptyList(), false))
        profiles.forEachIndexed { i, p ->
            val raw = NativeCore.nativeProbe(EngineConfigFactory.strategyJson(settings, p).toString(), hosts, dns, timeoutMs.toLong())
            val report = runCatching { json.decodeFromString(ProbeReport.serializer(), raw) }
                .getOrElse { ProbeReport(error = it.message ?: "parse error") }
            results += FinderResult(p, report)
            emit(FinderProgress(i + 1, profiles.size, profiles.getOrNull(i + 1), rank(results), i + 1 == profiles.size))
        }
    }.flowOn(Dispatchers.IO)

    companion object {
        fun rank(results: List<FinderResult>): List<FinderResult> =
            results.sortedWith(
                compareByDescending<FinderResult> { it.score }
                    .thenBy { it.report.avg_latency_ms ?: Long.MAX_VALUE },
            )
    }
}
