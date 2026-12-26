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

    /** The profile chosen in [settings], custom ones included; the default when it no longer exists. */
    fun selected(settings: AppSettings): StrategyProfile {
        val all = settings.customStrategies + catalog.profiles
        return all.firstOrNull { it.id == settings.selectedStrategyId }
            ?: all.firstOrNull { it.id == AppSettings.DEFAULT_STRATEGY_ID }
            ?: catalog.profiles.first()
    }

    fun categoryName(id: String): String = catalog.categories.firstOrNull { it.id == id }?.name ?: id
}
