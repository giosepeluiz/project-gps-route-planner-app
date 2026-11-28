package de.arqueirover.tripservice

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat

/**
 * Serviço em primeiro plano da viagem: a notificação fixa e um bloqueio de energia
 * parcial mantêm o app vivo com a tela apagada, para o GPS continuar sendo lido.
 */
class TripService : Service() {
  private var wakeLock: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val title = intent?.getStringExtra(EXTRA_TITLE) ?: "Viagem em andamento"
    val text = intent?.getStringExtra(EXTRA_TEXT) ?: ""
    ensureChannel()

    // Tocar na notificação volta para o app.
    val launch = packageManager.getLaunchIntentForPackage(packageName)
    val tap = launch?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    val notification: Notification = NotificationCompat.Builder(this, CHANNEL_ID)
      .setContentTitle(title)
      .setContentText(text)
      .setSmallIcon(applicationInfo.icon)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setCategory(NotificationCompat.CATEGORY_NAVIGATION)
      .setContentIntent(tap)
      .build()

    try {
      if (Build.VERSION.SDK_INT >= 29) {
        startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION)
      } else {
        startForeground(NOTIFICATION_ID, notification)
      }
    } catch (e: SecurityException) {
      // Sem a permissão de localização o Android recusa o serviço de localização: segue sem ele.
      stopSelf()
      return START_NOT_STICKY
    }

    if (wakeLock == null) {
      val power = getSystemService(POWER_SERVICE) as PowerManager
      wakeLock = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rotas:viagem").apply {
        setReferenceCounted(false)
        // Limite de segurança: 12 horas; a viagem renova ao reiniciar.
        acquire(12 * 60 * 60 * 1000L)
      }
    }
    return START_STICKY
  }

  override fun onDestroy() {
    wakeLock?.let { if (it.isHeld) it.release() }
    wakeLock = null
    super.onDestroy()
  }

  private fun ensureChannel() {
    if (Build.VERSION.SDK_INT < 26) return
    val manager = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
    if (manager.getNotificationChannel(CHANNEL_ID) == null) {
      manager.createNotificationChannel(
        NotificationChannel(CHANNEL_ID, "Viagem", NotificationManager.IMPORTANCE_LOW).apply {
          description = "Mostra que o Planejador de Rotas está acompanhando a viagem."
          setShowBadge(false)
        },
      )
    }
  }

  companion object {
    const val CHANNEL_ID = "rotas-viagem"
    const val NOTIFICATION_ID = 4201
    const val EXTRA_TITLE = "title"
    const val EXTRA_TEXT = "text"
  }
}
