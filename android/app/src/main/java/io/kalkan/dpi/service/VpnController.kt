package io.kalkan.dpi.service

import android.content.Context
import android.content.Intent
import android.net.VpnService
import androidx.core.content.ContextCompat
import io.kalkan.dpi.domain.EngineStats
import io.kalkan.dpi.domain.VpnState
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Process-wide tunnel state shared by the service, UI and Quick Settings tile. */
object VpnController {
    private val _state = MutableStateFlow<VpnState>(VpnState.Disconnected)
    val state: StateFlow<VpnState> = _state.asStateFlow()

    /** Live engine counters. Polled by the service only while someone collects this flow. */
    val stats = MutableStateFlow(EngineStats())

    private var appContext: Context? = null

    fun init(context: Context) {
        appContext = context.applicationContext
    }

    internal fun update(s: VpnState) {
        _state.value = s
        // Active Quick Settings tile: ask the system to refresh it only when state changes.
        appContext?.let { KalkanTileService.requestUpdate(it) }
    }

    val isActive: Boolean
        get() = when (state.value) {
            is VpnState.Connected, VpnState.Connecting -> true
            else -> false
        }

    /** True when the user still has to grant the VPN permission dialog. */
    fun needsPermission(context: Context): Boolean = VpnService.prepare(context) != null

    fun connect(context: Context) {
        val i = Intent(context, KalkanVpnService::class.java).setAction(KalkanVpnService.ACTION_CONNECT)
        ContextCompat.startForegroundService(context, i)
    }

    fun disconnect(context: Context) {
        if (!isActive) return
        val i = Intent(context, KalkanVpnService::class.java).setAction(KalkanVpnService.ACTION_DISCONNECT)
        context.startService(i)
    }

    /** Re-reads settings and restarts the tunnel (strategy/DNS/app filter changed). */
    fun reloadIfRunning(context: Context) {
        if (state.value is VpnState.Connected) {
            val i = Intent(context, KalkanVpnService::class.java).setAction(KalkanVpnService.ACTION_RELOAD)
            context.startService(i)
        }
    }

    /** Starts (or refreshes) the standby service that applies the network rules. */
    fun startAutomation(context: Context) {
        val i = Intent(context, KalkanVpnService::class.java).setAction(KalkanVpnService.ACTION_AUTOMATION)
        ContextCompat.startForegroundService(context, i)
    }

    /** Notifies a running service that automation settings changed. */
    fun refreshAutomationIfRunning(context: Context) {
        if (state.value !is VpnState.Disconnected && state.value !is VpnState.Error) startAutomation(context)
    }

    fun toggle(context: Context) {
        if (isActive) disconnect(context) else connect(context)
    }
}
