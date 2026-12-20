package io.kalkan.dpi

import android.app.Application
import io.kalkan.dpi.data.InstalledAppsRepository
import io.kalkan.dpi.data.SettingsRepository
import io.kalkan.dpi.data.StrategyRepository
import io.kalkan.dpi.domain.FeatureEntitlementProvider
import io.kalkan.dpi.flavor.Flavor
import io.kalkan.dpi.service.Notifications
import io.kalkan.dpi.service.VpnController

/** Manual dependency container (no DI framework: smaller APK, faster cold start). */
class AppContainer(app: Application) {
    val settings = SettingsRepository(app)
    val strategies = StrategyRepository(app)
    val installedApps = InstalledAppsRepository(app)
    val entitlements: FeatureEntitlementProvider = Flavor.createEntitlements(app)
}

class KalkanApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
        Notifications.createChannels(this)
        VpnController.init(this)
    }
}

val android.content.Context.container: AppContainer
    get() = (applicationContext as KalkanApplication).container
