package io.kalkan.dpi.service

import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.core.app.ServiceCompat
import io.kalkan.dpi.container
import io.kalkan.dpi.core.NativeCore
import io.kalkan.dpi.data.EngineConfigFactory
import io.kalkan.dpi.domain.AppSettings
import io.kalkan.dpi.domain.EngineStats
import io.kalkan.dpi.domain.ProFeature
import io.kalkan.dpi.domain.VpnState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json

/**
 * Local VPN: hands the TUN fd to the Rust engine, which terminates every connection in a
 * userspace TCP/IP stack and re-sends it with the selected desync strategy. Nothing leaves
 * the device through a remote server.
 *
 * With automation enabled the service stays in a cheap *standby* (foreground, no tunnel,
 * no polling) and reacts to network callbacks: auto-connect on mobile data, auto-disconnect
 * on trusted Wi-Fi SSIDs.
 */
class KalkanVpnService : VpnService() {

    companion object {
        const val ACTION_CONNECT = "io.kalkan.dpi.CONNECT"
        const val ACTION_DISCONNECT = "io.kalkan.dpi.DISCONNECT"
        const val ACTION_RELOAD = "io.kalkan.dpi.RELOAD"
        /** Start or refresh automation (rules re-read from settings). */
        const val ACTION_AUTOMATION = "io.kalkan.dpi.AUTOMATION"
        /** Stop tunnel and automation, end the service. */
        const val ACTION_STOP_ALL = "io.kalkan.dpi.STOP_ALL"
        private const val TAG = "KalkanVpn"
        private const val TUN_V4 = "10.120.0.1"
        private const val TUN_V6 = "fd00:6b61:6c6b::1"
        /** Virtual resolver: every UDP/53 packet is answered by the Rust DoH resolver. */
        private const val VIRTUAL_DNS = "10.120.0.53"
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val lock = Mutex()
    private var engineHandle = 0L
    private var monitorJob: Job? = null
    private val json = Json { ignoreUnknownKeys = true }

    private var rules: NetworkRules? = null
    private var automationActive = false
    /** Last explicit user choice; applies on networks without a matching rule. */
    private var userWantsOn = false
    /** A manual connect/disconnect wins over the rules until the network changes. */
    private var manualOverride: NetworkSnapshot? = null
    private var manualPending = false

    private fun markManual() {
        val s = rules?.snapshot()
        if (s != null && s.type != NetworkSnapshot.Type.NONE) manualOverride = s else manualPending = true
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_DISCONNECT -> {
                userWantsOn = false
                markManual()
                scope.launch {
                    stopTunnel()
                    if (automationActive) enterStandby("Elle durduruldu · otomasyon izliyor") else shutdown()
                }
            }
            ACTION_STOP_ALL -> scope.launch { stopAutomation(); stopTunnel(); shutdown() }
            ACTION_RELOAD -> scope.launch { lock.withLock { if (engineHandle != 0L) startTunnelLocked() } }
            ACTION_AUTOMATION -> {
                goForeground("Kalkan otomasyonu", "Ağ değişiklikleri izleniyor", standby = true)
                scope.launch { refreshAutomation() }
            }
            // ACTION_CONNECT, or null / "android.net.VpnService" when started by Always-on VPN.
            else -> {
                userWantsOn = true
                markManual()
                goForeground("Bağlanıyor…", "Tünel hazırlanıyor")
                scope.launch {
                    startTunnel()
                    refreshAutomation()
                }
            }
        }
        return START_STICKY
    }

    private fun goForeground(title: String, text: String, standby: Boolean = false) {
        val n = Notifications.vpn(this, title, text, showStop = true, stopAll = standby)
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
        ServiceCompat.startForeground(this, Notifications.ID_VPN, n, type)
    }

    // ---------------------------------------------------------------- automation

    private suspend fun refreshAutomation() {
        val settings = container.settings.current()
        val allowed = container.entitlements.isUnlocked(ProFeature.SMART_NETWORK_TRIGGERS)
        if (!settings.automationEnabled || !allowed) {
            stopAutomation()
            if (engineHandle == 0L && VpnController.state.value !is VpnState.Connecting) shutdown()
            return
        }
        automationActive = true
        val existing = rules
        if (existing != null) {
            // Settings changed: re-evaluate the current network with the new rules.
            onNetworkChanged(existing.snapshot())
        } else {
            // The first callback (existing networks) triggers the initial evaluation.
            rules = NetworkRules(this) { snapshot -> scope.launch { onNetworkChanged(snapshot) } }.also { it.start() }
        }
    }

    private fun stopAutomation() {
        automationActive = false
        rules?.stop()
        rules = null
    }

    private suspend fun onNetworkChanged(net: NetworkSnapshot) {
        if (!automationActive) return
        if (manualPending) {
            manualOverride = net
            manualPending = false
        }
        val settings = container.settings.current()
        val decision = if (net == manualOverride) {
            RuleDecision.KEEP
        } else {
            manualOverride = null
            RuleEngine.decide(settings, net)
        }
        Log.i(TAG, "network $net -> $decision")
        when (decision) {
            RuleDecision.CONNECT -> if (engineHandle == 0L) startTunnel()
            RuleDecision.DISCONNECT -> {
                stopTunnel()
                enterStandby("Güvenilir Wi-Fi: ${net.ssid}")
            }
            RuleDecision.KEEP -> when {
                userWantsOn && engineHandle == 0L -> startTunnel()
                !userWantsOn && engineHandle != 0L -> { stopTunnel(); enterStandby("Otomasyon izliyor") }
                engineHandle == 0L -> enterStandby("Otomasyon izliyor")
            }
        }
    }

    private fun enterStandby(reason: String) {
        VpnController.update(VpnState.Standby(reason))
        goForeground("Kalkan beklemede", reason, standby = true)
    }

    // ---------------------------------------------------------------- tunnel

    suspend fun startTunnel() = lock.withLock { startTunnelLocked() }

    private suspend fun startTunnelLocked() {
        VpnController.update(VpnState.Connecting)
        val settings = container.settings.current()
        val profile = container.strategies.findOrDefault(settings.selectedStrategyId)
        stopEngineLocked()

        val pfd: ParcelFileDescriptor = try {
            buildInterface(settings).establish()
        } catch (e: Exception) {
            Log.e(TAG, "establish failed", e)
            null
        } ?: run {
            fail("VPN izni yok veya başka bir VPN etkin")
            return
        }

        val fd = pfd.detachFd() // ownership moves to Rust (closed when the engine stops)
        val handle = NativeCore.nativeStart(fd, EngineConfigFactory.engineJson(settings, profile), this)
        if (handle == 0L) {
            fail("Motor başlatılamadı: ${NativeCore.nativeLastError()}")
            return
        }
        engineHandle = handle
        VpnController.update(VpnState.Connected(profile.name, System.currentTimeMillis()))
        goForeground("Kalkan etkin", profile.name)
        startMonitor()
    }

    private fun buildInterface(settings: AppSettings): Builder {
        val b = Builder()
            .setSession("Kalkan DPI")
            .setMtu(EngineConfigFactory.MTU)
            .addAddress(TUN_V4, 32)
            .addRoute("0.0.0.0", 0)
            .addDnsServer(VIRTUAL_DNS)
            .setBlocking(false)
        // IPv6 leak protection: route all IPv6 into the tunnel even when it is blocked there.
        b.addAddress(TUN_V6, 128).addRoute("::", 0)
        AppFilter.apply(this, b, settings)
        return b
    }

    /** Watches engine health; polls stats only while the UI is observing them (battery). */
    private fun startMonitor() {
        monitorJob?.cancel()
        monitorJob = scope.launch {
            while (isActive) {
                val h = engineHandle
                if (h == 0L) break
                if (!NativeCore.nativeIsRunning(h)) {
                    Log.w(TAG, "engine stopped (TUN closed)")
                    lock.withLock { stopEngineLocked() }
                    fail("Tünel kapandı")
                    if (automationActive) enterStandby("Tünel kapandı · otomasyon izliyor") else shutdown()
                    break
                }
                if (VpnController.stats.subscriptionCount.value > 0) {
                    runCatching { json.decodeFromString(EngineStats.serializer(), NativeCore.nativeStats(h)) }
                        .onSuccess { VpnController.stats.value = it }
                    delay(1_000)
                } else {
                    delay(15_000)
                }
            }
        }
    }

    private fun stopEngineLocked() {
        val h = engineHandle
        engineHandle = 0L
        if (h != 0L) NativeCore.nativeStop(h)
    }

    suspend fun stopTunnel() = lock.withLock {
        monitorJob?.cancel()
        stopEngineLocked()
    }

    private fun fail(msg: String) {
        Log.e(TAG, msg)
        VpnController.update(VpnState.Error(msg))
    }

    private fun shutdown() {
        if (VpnController.state.value !is VpnState.Error) VpnController.update(VpnState.Disconnected)
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onRevoke() {
        // Another VPN took over or the user revoked permission in system settings.
        scope.launch { stopAutomation(); stopTunnel(); VpnController.update(VpnState.Disconnected); shutdown() }
    }

    override fun onDestroy() {
        rules?.stop()
        val h = engineHandle
        engineHandle = 0L
        if (h != 0L) NativeCore.nativeStop(h)
        if (VpnController.state.value !is VpnState.Error) VpnController.update(VpnState.Disconnected)
        scope.cancel()
        super.onDestroy()
    }
}
