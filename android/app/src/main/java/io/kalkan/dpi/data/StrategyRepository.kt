package io.kalkan.dpi.data

import android.content.Context
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.StrategyCatalog
import io.kalkan.dpi.domain.StrategyProfile
import kotlinx.serialization.json.Json

/** Loads the bundled strategy catalog from `assets/strategies.json` (once, lazily). */
class StrategyRepository(private val context: Context) {
    private val json = Json { ignoreUnknownKeys = true }

    val catalog: StrategyCatalog by lazy {
        context.assets.open("strategies.json").bufferedReader().use { json.decodeFromString(StrategyCatalog.serializer(), it.readText()) }
    }

    fun find(id: String): StrategyProfile? = catalog.profiles.firstOrNull { it.id == id }

    fun findOrDefault(id: String): StrategyProfile =
        find(id) ?: find(AppSettings.DEFAULT_STRATEGY_ID) ?: catalog.profiles.first()

    fun categoryName(id: String): String = catalog.categories.firstOrNull { it.id == id }?.name ?: id
}
