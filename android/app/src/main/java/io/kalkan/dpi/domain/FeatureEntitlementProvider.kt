package io.kalkan.dpi.domain

import android.app.Activity
import kotlinx.coroutines.flow.StateFlow

enum class ProFeature(val label: String) {
    AUTO_STRATEGY_FINDER("Otomatik Strateji Bulucu"),
    SMART_NETWORK_TRIGGERS("Akıllı Ağ Tetikleyicileri"),
}

/**
 * Decides which features are unlocked. `foss` unlocks everything; `play` is backed by
 * Google Play Billing (implemented only in the play source set).
 */
interface FeatureEntitlementProvider {
    val isPro: StateFlow<Boolean>

    /** True when this build can sell Pro (play flavor). */
    val canPurchase: Boolean

    fun isUnlocked(feature: ProFeature): Boolean = isPro.value

    suspend fun purchasePro(activity: Activity): Result<Unit>

    fun refresh() {}
}
