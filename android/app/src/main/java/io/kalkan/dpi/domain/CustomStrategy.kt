package io.kalkan.dpi.domain

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put

/** Mirrors `dpi_core::config::DesyncMode`. */
enum class DesyncMode(val id: String, val label: String) {
    NONE("none", "Yok"),
    SPLIT("split", "Split"),
    DISORDER("disorder", "Disorder"),
    OOB("oob", "OOB"),
    DISOOB("disoob", "Disorder + OOB");

    val usesTtl: Boolean get() = this == DISORDER || this == DISOOB
}

/** Editable form of a strategy's `params`. Text fields stay as typed until they are valid. */
data class StrategyForm(
    val mode: DesyncMode = DesyncMode.SPLIT,
    val positions: String = "",
    val tlsRecordSplit: String = "",
    val disorderTtl: String = "1",
    val delayMs: String = "0",
    val headerMixcase: Boolean = false,
    val domainMixcase: Boolean = false,
    val removeSpace: Boolean = false,
) {
    val positionsValid: Boolean get() = mode == DesyncMode.NONE || positionList().let { l -> l.isNotEmpty() && l.all(::isPosition) }
    val tlsRecordSplitValid: Boolean get() = tlsRecordSplit.isBlank() || isPosition(tlsRecordSplit.trim())
    val ttlValid: Boolean get() = !mode.usesTtl || disorderTtl.toIntOrNull() in 1..255
    val delayValid: Boolean get() = delayMs.toIntOrNull() in 0..MAX_DELAY_MS

    /** False for a strategy that would send everything unchanged. */
    val doesSomething: Boolean
        get() = mode != DesyncMode.NONE || tlsRecordSplit.isNotBlank() || headerMixcase || domainMixcase || removeSpace

    val valid: Boolean get() = positionsValid && tlsRecordSplitValid && ttlValid && delayValid && doesSomething

    private fun positionList() = positions.split(',').map { it.trim() }.filter { it.isNotEmpty() }

    /** Call only when [valid]. */
    fun toParams(): JsonObject = buildJsonObject {
        put("mode", mode.id)
        if (mode != DesyncMode.NONE) {
            put("positions", buildJsonArray { positionList().forEach { add(JsonPrimitive(it)) } })
            put("delay_ms", delayMs.toInt())
        }
        if (tlsRecordSplit.isNotBlank()) put("tls_record_split", tlsRecordSplit.trim())
        if (mode.usesTtl) put("disorder_ttl", disorderTtl.toInt())
        if (headerMixcase || domainMixcase || removeSpace) {
            put("http", buildJsonObject {
                put("header_mixcase", headerMixcase)
                put("domain_mixcase", domainMixcase)
                put("remove_space", removeSpace)
            })
        }
    }

    companion object {
        const val CATEGORY = "custom"
        const val MAX_DELAY_MS = 1000

        /** Same syntax as `PosSpec` in the core: `1`, `sni`, `sni+2`, `sni_mid`, `sni_end-1`. */
        private val POSITION = Regex("""\d{1,4}|(sni|host|sni_mid|host_mid|mid|sni_end|host_end|end)([+-]\d{1,4})?""", RegexOption.IGNORE_CASE)

        private fun isPosition(s: String) = POSITION.matches(s) && s.toIntOrNull() != 0

        fun from(params: JsonObject): StrategyForm {
            val d = StrategyForm()
            val http = params["http"] as? JsonObject
            fun flag(key: String) = (http?.get(key) as? JsonPrimitive)?.booleanOrNull ?: false
            return StrategyForm(
                mode = DesyncMode.entries.firstOrNull { it.id == params["mode"].text() } ?: DesyncMode.NONE,
                positions = (params["positions"] as? JsonArray).orEmpty().mapNotNull { it.text() }.joinToString(", "),
                tlsRecordSplit = params["tls_record_split"].text().orEmpty(),
                disorderTtl = params["disorder_ttl"].text() ?: d.disorderTtl,
                delayMs = params["delay_ms"].text() ?: d.delayMs,
                headerMixcase = flag("header_mixcase"),
                domainMixcase = flag("domain_mixcase"),
                removeSpace = flag("remove_space"),
            )
        }

        private fun JsonElement?.text(): String? = (this as? JsonPrimitive)?.contentOrNull
    }
}
