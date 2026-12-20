package io.kalkan.dpi.service

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.net.VpnService
import android.util.Log
import io.kalkan.dpi.domain.AppFilterMode
import io.kalkan.dpi.domain.AppSettings

/**
 * Split tunneling presets. Kalkan itself is never routed through its own tunnel, so the
 * Rust engine's outbound sockets and the strategy prober always see the real network.
 */
object AppFilter {
    /** Communication apps commonly affected by DPI blocking in Türkiye. */
    val COMMUNICATION_PACKAGES = listOf(
        "com.discord",
        "org.telegram.messenger",
        "org.telegram.messenger.web",
        "org.thunderdog.challegram",
        "com.whatsapp",
        "com.whatsapp.w4b",
        "org.thoughtcrime.securesms",
        "im.vector.app",
        "com.Slack",
        "com.roblox.client",
    )

    sealed interface Resolved {
        data class Only(val packages: Set<String>) : Resolved
        data class AllExcept(val packages: Set<String>) : Resolved
    }

    fun isInstalled(pm: PackageManager, pkg: String): Boolean = try {
        pm.getApplicationInfo(pkg, 0); true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }

    /** Packages that can open arbitrary https links, i.e. installed web browsers. */
    fun detectBrowsers(context: Context): Set<String> {
        val pm = context.packageManager
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com/")).addCategory(Intent.CATEGORY_BROWSABLE)
        return pm.queryIntentActivities(intent, PackageManager.MATCH_ALL).map { it.activityInfo.packageName }.toSet()
    }

    fun communicationAndBrowsers(context: Context): Set<String> {
        val pm = context.packageManager
        return (COMMUNICATION_PACKAGES.filter { isInstalled(pm, it) } + detectBrowsers(context)).toSet()
    }

    fun resolve(context: Context, settings: AppSettings): Resolved {
        val self = context.packageName
        val only = when (settings.appFilterMode) {
            AppFilterMode.ALL -> null
            AppFilterMode.COMM_BROWSERS -> communicationAndBrowsers(context)
            AppFilterMode.CUSTOM -> settings.customApps.filter { isInstalled(context.packageManager, it) }.toSet()
        }?.minus(self)
        // An empty allow-list would make Android route EVERY app (including Kalkan): fall back.
        return if (only.isNullOrEmpty()) Resolved.AllExcept(setOf(self)) else Resolved.Only(only)
    }

    fun apply(context: Context, builder: VpnService.Builder, settings: AppSettings): Resolved {
        val r = resolve(context, settings)
        when (r) {
            is Resolved.Only -> r.packages.forEach { pkg ->
                try { builder.addAllowedApplication(pkg) } catch (e: PackageManager.NameNotFoundException) { Log.w("AppFilter", "missing $pkg") }
            }
            is Resolved.AllExcept -> r.packages.forEach { pkg ->
                try { builder.addDisallowedApplication(pkg) } catch (e: PackageManager.NameNotFoundException) { Log.w("AppFilter", "missing $pkg") }
            }
        }
        return r
    }
}
