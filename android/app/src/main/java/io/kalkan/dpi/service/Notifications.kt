package io.kalkan.dpi.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import io.kalkan.dpi.R
import io.kalkan.dpi.ui.MainActivity

object Notifications {
    const val CHANNEL_VPN = "vpn"
    const val ID_VPN = 1

    fun createChannels(context: Context) {
        val nm = context.getSystemService(NotificationManager::class.java)
        val ch = NotificationChannel(CHANNEL_VPN, context.getString(R.string.channel_vpn), NotificationManager.IMPORTANCE_LOW).apply {
            description = context.getString(R.string.channel_vpn_desc)
            setShowBadge(false)
        }
        nm.createNotificationChannel(ch)
    }

    fun vpn(context: Context, title: String, text: String, showStop: Boolean, stopAll: Boolean = false): Notification {
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val b = NotificationCompat.Builder(context, CHANNEL_VPN)
            .setSmallIcon(R.drawable.ic_shield)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        if (showStop) {
            val stop = PendingIntent.getService(
                context, 1,
                Intent(context, KalkanVpnService::class.java)
                    .setAction(if (stopAll) KalkanVpnService.ACTION_STOP_ALL else KalkanVpnService.ACTION_DISCONNECT),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            b.addAction(0, if (stopAll) "Otomasyonu kapat" else "Kes", stop)
        }
        return b.build()
    }
}
