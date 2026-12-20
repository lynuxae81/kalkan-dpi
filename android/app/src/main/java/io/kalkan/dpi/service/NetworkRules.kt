package io.kalkan.dpi.service

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import io.kalkan.dpi.domain.AppSettings
import java.util.concurrent.ConcurrentHashMap

/** The physical network the device currently uses (never the VPN itself). */
data class NetworkSnapshot(val type: Type, val ssid: String?) {
    enum class Type { WIFI, CELLULAR, OTHER, NONE }
}

/** What the automation rules want the tunnel to do on a given network. */
enum class RuleDecision { CONNECT, DISCONNECT, KEEP }

object RuleEngine {
    fun decide(settings: AppSettings, net: NetworkSnapshot): RuleDecision = when {
        net.type == NetworkSnapshot.Type.WIFI && net.ssid != null && net.ssid in settings.stopOnSsids -> RuleDecision.DISCONNECT
        net.type == NetworkSnapshot.Type.CELLULAR && settings.autoStartOnMobile -> RuleDecision.CONNECT
        else -> RuleDecision.KEEP
    }
}

/**
 * Event-driven network watcher (no polling, no wake locks). Tracks non-VPN networks so that
 * our own tunnel becoming the default network does not hide the real Wi-Fi/cellular link.
 * Changes are debounced to avoid flapping while the radio hands over.
 */
class NetworkRules(context: Context, private val onChange: (NetworkSnapshot) -> Unit) {
    private val appContext = context.applicationContext
    private val cm = appContext.getSystemService(ConnectivityManager::class.java)
    private val networks = ConcurrentHashMap<Network, NetworkCapabilities>()
    private val handler = Handler(Looper.getMainLooper())
    private var registered = false
    private var last: NetworkSnapshot? = null
    private val emit = Runnable {
        val s = snapshot()
        if (s != last) {
            last = s
            onChange(s)
        }
    }

    private val callback: ConnectivityManager.NetworkCallback =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            object : ConnectivityManager.NetworkCallback(FLAG_INCLUDE_LOCATION_INFO) {
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) = update(network, caps)
                override fun onLost(network: Network) = lost(network)
            }
        } else {
            object : ConnectivityManager.NetworkCallback() {
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) = update(network, caps)
                override fun onLost(network: Network) = lost(network)
            }
        }

    private fun update(network: Network, caps: NetworkCapabilities) {
        networks[network] = caps
        schedule()
    }

    private fun lost(network: Network) {
        networks.remove(network)
        schedule()
    }

    private fun schedule() {
        handler.removeCallbacks(emit)
        handler.postDelayed(emit, 1_500)
    }

    fun start() {
        if (registered) return
        val req = NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
            .build()
        cm.registerNetworkCallback(req, callback, handler)
        registered = true
    }

    fun stop() {
        if (!registered) return
        runCatching { cm.unregisterNetworkCallback(callback) }
        handler.removeCallbacks(emit)
        registered = false
        last = null
    }

    fun snapshot(): NetworkSnapshot {
        val all = networks.values
        // Android prefers a validated Wi-Fi over cellular for the default route.
        val wifi = all.firstOrNull { it.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) }
        return when {
            wifi != null -> NetworkSnapshot(NetworkSnapshot.Type.WIFI, ssidOf(appContext, wifi))
            all.any { it.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) } -> NetworkSnapshot(NetworkSnapshot.Type.CELLULAR, null)
            all.isNotEmpty() -> NetworkSnapshot(NetworkSnapshot.Type.OTHER, null)
            else -> NetworkSnapshot(NetworkSnapshot.Type.NONE, null)
        }
    }

    companion object {
        private fun clean(raw: String?): String? {
            val s = raw?.trim()?.removePrefix("\"")?.removeSuffix("\"")
            return if (s.isNullOrEmpty() || s == WifiManager.UNKNOWN_SSID.trim('"') || s == "<unknown ssid>") null else s
        }

        /** SSID needs location permission (and location services on) since Android 8.1/10. */
        fun ssidOf(context: Context, caps: NetworkCapabilities?): String? {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                clean((caps?.transportInfo as? WifiInfo)?.ssid)?.let { return it }
            }
            return currentWifiSsid(context)
        }

        @Suppress("DEPRECATION")
        fun currentWifiSsid(context: Context): String? {
            val wm = context.applicationContext.getSystemService(WifiManager::class.java) ?: return null
            return clean(wm.connectionInfo?.ssid)
        }
    }
}
