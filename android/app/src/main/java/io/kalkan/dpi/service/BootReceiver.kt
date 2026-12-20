package io.kalkan.dpi.service

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.VpnService
import io.kalkan.dpi.container
import io.kalkan.dpi.domain.ProFeature
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** Restores the tunnel / automation standby after reboot or app update (FGS start is allowed here). */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        if (VpnService.prepare(context) != null) return // consent not granted yet
        val pending = goAsync()
        CoroutineScope(Dispatchers.Default).launch {
            try {
                val c = context.container
                val s = c.settings.current()
                val automation = s.automationEnabled && c.entitlements.isUnlocked(ProFeature.SMART_NETWORK_TRIGGERS)
                when {
                    automation -> VpnController.startAutomation(context)
                    s.startOnBoot -> VpnController.connect(context)
                }
            } finally {
                pending.finish()
            }
        }
    }
}
