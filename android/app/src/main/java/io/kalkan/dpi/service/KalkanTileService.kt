package io.kalkan.dpi.service

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import io.kalkan.dpi.R
import io.kalkan.dpi.domain.VpnState
import io.kalkan.dpi.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Quick Settings tile: one tap connects/disconnects and the subtitle shows the active
 * strategy. Declared as an *active* tile, so it is only bound when its state changes.
 */
class KalkanTileService : TileService() {
    companion object {
        fun requestUpdate(context: Context) {
            runCatching { requestListeningState(context, ComponentName(context, KalkanTileService::class.java)) }
        }
    }

    private var scope: CoroutineScope? = null
    private var job: Job? = null

    override fun onStartListening() {
        super.onStartListening()
        val s = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        scope = s
        job = s.launch { VpnController.state.collect { render(it) } }
    }

    override fun onStopListening() {
        job?.cancel()
        scope?.cancel()
        scope = null
        super.onStopListening()
    }

    private fun render(state: VpnState) {
        val tile = qsTile ?: return
        tile.icon = Icon.createWithResource(this, R.drawable.ic_shield)
        tile.label = getString(R.string.tile_label)
        tile.state = when (state) {
            is VpnState.Connected, VpnState.Connecting -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            tile.subtitle = when (state) {
                is VpnState.Connected -> state.strategyName
                VpnState.Connecting -> "Bağlanıyor…"
                is VpnState.Standby -> "Beklemede"
                is VpnState.Error -> "Hata"
                VpnState.Disconnected -> "Kapalı"
            }
        }
        tile.updateTile()
    }

    override fun onClick() {
        super.onClick()
        if (VpnController.isActive) {
            VpnController.disconnect(this)
            return
        }
        if (VpnController.needsPermission(this)) {
            // The consent dialog needs an Activity: open the app (and collapse the shade).
            openApp()
            return
        }
        VpnController.connect(this)
    }

    @SuppressLint("StartActivityAndCollapseDeprecated")
    private fun openApp() {
        val intent = Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE))
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }
}
