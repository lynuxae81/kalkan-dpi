package io.kalkan.dpi.ui.screens

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.kalkan.dpi.domain.FeatureEntitlementProvider
import io.kalkan.dpi.domain.ProFeature
import io.kalkan.dpi.flavor.FlavorSupportSection

/** Shows [content] when [feature] is unlocked, otherwise an explanation plus the flavor's upsell. */
@Composable
fun ProGate(entitlements: FeatureEntitlementProvider, feature: ProFeature, content: @Composable () -> Unit) {
    val pro by entitlements.isPro.collectAsStateWithLifecycle()
    if (pro || entitlements.isUnlocked(feature)) {
        content()
    } else {
        SectionCard("${feature.label} · Pro") {
            Text(
                "Bu özellik Kalkan Pro ile açılır. Temel DPI atlatma, DoH ve uygulama filtreleri ücretsizdir.",
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        FlavorSupportSection(entitlements)
    }
}
