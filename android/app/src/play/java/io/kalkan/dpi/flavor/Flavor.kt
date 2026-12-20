package io.kalkan.dpi.flavor

import android.app.Activity
import android.content.Context
import android.util.Log
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.PurchasesUpdatedListener
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams
import com.android.billingclient.api.acknowledgePurchase
import com.android.billingclient.api.queryProductDetails
import com.android.billingclient.api.queryPurchasesAsync
import io.kalkan.dpi.domain.FeatureEntitlementProvider
import io.kalkan.dpi.domain.ProFeature
import io.kalkan.dpi.ui.screens.SectionCard
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/** Google Play build: Pro features are unlocked by a one-time in-app purchase. */
object Flavor {
    fun createEntitlements(context: Context): FeatureEntitlementProvider = PlayEntitlementProvider(context.applicationContext)
}

class PlayEntitlementProvider(context: Context) : FeatureEntitlementProvider, PurchasesUpdatedListener {
    companion object {
        const val PRODUCT_PRO = "kalkan_pro"
        private const val TAG = "KalkanBilling"
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val _isPro = MutableStateFlow(false)
    override val isPro: StateFlow<Boolean> = _isPro
    override val canPurchase = true

    private val client: BillingClient = BillingClient.newBuilder(context)
        .setListener(this)
        .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build())
        .build()

    init {
        refresh()
    }

    override fun isUnlocked(feature: ProFeature): Boolean = _isPro.value

    override fun refresh() {
        if (client.isReady) {
            scope.launch { syncPurchases() }
            return
        }
        client.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(result: BillingResult) {
                if (result.responseCode == BillingClient.BillingResponseCode.OK) scope.launch { syncPurchases() }
            }

            override fun onBillingServiceDisconnected() {}
        })
    }

    private suspend fun syncPurchases() {
        val r = client.queryPurchasesAsync(QueryPurchasesParams.newBuilder().setProductType(BillingClient.ProductType.INAPP).build())
        handle(r.purchasesList)
    }

    private suspend fun handle(purchases: List<Purchase>) {
        var pro = false
        for (p in purchases) {
            if (PRODUCT_PRO !in p.products || p.purchaseState != Purchase.PurchaseState.PURCHASED) continue
            pro = true
            if (!p.isAcknowledged) {
                client.acknowledgePurchase(AcknowledgePurchaseParams.newBuilder().setPurchaseToken(p.purchaseToken).build())
            }
        }
        _isPro.value = pro
    }

    override fun onPurchasesUpdated(result: BillingResult, purchases: MutableList<Purchase>?) {
        if (result.responseCode == BillingClient.BillingResponseCode.OK && purchases != null) {
            scope.launch { handle(purchases) }
        } else {
            Log.i(TAG, "purchase result ${result.responseCode}: ${result.debugMessage}")
        }
    }

    override suspend fun purchasePro(activity: Activity): Result<Unit> = runCatching {
        check(client.isReady) { "Google Play Faturalandırma hazır değil" }
        val params = QueryProductDetailsParams.newBuilder().setProductList(
            listOf(
                QueryProductDetailsParams.Product.newBuilder()
                    .setProductId(PRODUCT_PRO)
                    .setProductType(BillingClient.ProductType.INAPP)
                    .build(),
            ),
        ).build()
        val details = client.queryProductDetails(params).productDetailsList?.firstOrNull()
            ?: error("Ürün bulunamadı")
        val flow = BillingFlowParams.newBuilder().setProductDetailsParamsList(
            listOf(BillingFlowParams.ProductDetailsParams.newBuilder().setProductDetails(details).build()),
        ).build()
        val r = client.launchBillingFlow(activity, flow)
        check(r.responseCode == BillingClient.BillingResponseCode.OK) { r.debugMessage }
    }
}

@Composable
fun FlavorSupportSection(entitlements: FeatureEntitlementProvider) {
    val pro by entitlements.isPro.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    SectionCard(if (pro) "Kalkan Pro etkin" else "Kalkan Pro") {
        Text(
            ProFeature.entries.joinToString(" · ") { it.label },
            style = MaterialTheme.typography.bodyMedium,
        )
        if (!pro) {
            Button(onClick = { (ctx as? Activity)?.let { a -> scope.launch { entitlements.purchasePro(a) } } }) {
                Text("Pro'ya yükselt")
            }
        }
    }
}
