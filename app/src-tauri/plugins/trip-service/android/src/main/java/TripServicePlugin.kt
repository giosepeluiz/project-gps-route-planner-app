package de.arqueirover.tripservice

import android.Manifest
import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.verify.domain.DomainVerificationManager
import android.content.pm.verify.domain.DomainVerificationUserState
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.view.WindowManager
import android.webkit.WebView
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class StartArgs {
  var title: String = "Viagem em andamento"
  var text: String = ""
}

@InvokeArg
class AlertArgs {
  var title: String = ""
  var text: String = ""
}

@InvokeArg
class LeaveAlertArgs {
  var title: String = ""
  var text: String = ""
  var yesLabel: String = "Sim"
  var noLabel: String = "Ainda não"
}

@InvokeArg
class ScreenModeArgs {
  var keepAwake: Boolean = false
  var highBrightness: Boolean = false
  /** Brilho da viagem em porcentagem (20 a 100). */
  var brightness: Int = 80
}

@InvokeArg
class InstallArgs {
  var path: String = ""
}

@InvokeArg
class EventHandlerArgs {
  lateinit var handler: Channel
}

private const val ALIAS_NOTIFICATIONS = "notifications"
private const val ALERT_CHANNEL_ID = "rotas-avisos"
private const val LEAVE_NOTIFICATION_ID = 4399
private const val ACTION_LEAVE_YES = "de.arqueirover.tripservice.LEAVE_YES"
private const val ACTION_LEAVE_NO = "de.arqueirover.tripservice.LEAVE_NO"

private val SHARED_URL_REGEX =
  Regex("""(?i)(?:https?://(?:www\.)?rotas\.arqueirover\.de\S*|(?:www\.)?rotas\.arqueirover\.de/\S*|rotas://\S*|routes://\S*)""")

/** Recebe o toque nos botões "Sim, seguindo" / "Ainda não" da notificação de saída da parada. */
class LeaveActionReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent?) {
    val action = intent?.action ?: return
    if (action != ACTION_LEAVE_YES && action != ACTION_LEAVE_NO) return
    NotificationManagerCompat.from(context).cancel(LEAVE_NOTIFICATION_ID)
    TripServicePlugin.dispatchLeaveDecision(action == ACTION_LEAVE_YES)
  }
}

/**
 * Notificações, controle de tela/brilho da viagem e captura de links compartilhados no Android.
 */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = ALIAS_NOTIFICATIONS),
  ],
)
class TripServicePlugin(private val activity: Activity) : Plugin(activity) {
  private var alertId = 4300

  companion object {
    private var instance: TripServicePlugin? = null
    private var pendingLeaveDecision: Boolean? = null
    private var pendingSharedUrl: String? = null

    fun dispatchLeaveDecision(yes: Boolean) {
      val plugin = instance
      val ch = plugin?.channel
      if (ch != null) {
        val ev = JSObject().put("kind", "leaveDecision").put("yes", yes)
        ch.send(ev)
      } else {
        pendingLeaveDecision = yes
      }
    }
  }

  private var channel: Channel? = null

  override fun load(webView: WebView) {
    super.load(webView)
    instance = this
    captureIntent(activity.intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    captureIntent(intent)
  }

  private fun captureIntent(intent: Intent?) {
    if (intent == null) return
    val extracted: String? = when (intent.action) {
      Intent.ACTION_VIEW, "org.chromium.arc.intent.action.VIEW" -> intent.dataString
      Intent.ACTION_SEND -> {
        val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: ""
        SHARED_URL_REGEX.find(text)?.value?.trimEnd('.', ',', ';', ')', ']')
      }
      else -> null
    }
    if (!extracted.isNullOrBlank()) {
      val ch = channel
      if (ch != null) {
        ch.send(JSObject().put("kind", "sharedUrl").put("url", extracted))
      } else {
        pendingSharedUrl = extracted
      }
    }
  }

  @Command
  fun setEventHandler(invoke: Invoke) {
    val args = invoke.parseArgs(EventHandlerArgs::class.java)
    this.channel = args.handler
    pendingSharedUrl?.let { url ->
      pendingSharedUrl = null
      args.handler.send(JSObject().put("kind", "sharedUrl").put("url", url))
    }
    pendingLeaveDecision?.let { yes ->
      pendingLeaveDecision = null
      args.handler.send(JSObject().put("kind", "leaveDecision").put("yes", yes))
    }
    invoke.resolve()
  }

  @Command
  fun takeSharedUrl(invoke: Invoke) {
    val url = pendingSharedUrl
    pendingSharedUrl = null
    invoke.resolve(JSObject().put("url", url))
  }

  @Command
  fun takeLeaveDecision(invoke: Invoke) {
    val yes = pendingLeaveDecision
    pendingLeaveDecision = null
    val ret = JSObject()
    if (yes != null) ret.put("yes", yes)
    invoke.resolve(ret)
  }

  private fun canNotify(): Boolean =
    Build.VERSION.SDK_INT < 33 ||
      ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

  private fun ensureAlertChannel() {
    val manager = activity.getSystemService(Activity.NOTIFICATION_SERVICE) as NotificationManager
    if (Build.VERSION.SDK_INT >= 26 && manager.getNotificationChannel(ALERT_CHANNEL_ID) == null) {
      manager.createNotificationChannel(
        NotificationChannel(ALERT_CHANNEL_ID, "Avisos da viagem", NotificationManager.IMPORTANCE_HIGH).apply {
          description = "Mudança de rota, chegada a uma parada e próxima parada."
        },
      )
    }
  }

  /** Liga o serviço (ou atualiza o texto da notificação fixa, se já estiver ligado). */
  @Command
  fun start(invoke: Invoke) = launch(invoke)

  @Command
  fun update(invoke: Invoke) = launch(invoke)

  private fun launch(invoke: Invoke) {
    val args = invoke.parseArgs(StartArgs::class.java)
    val intent = Intent(activity, TripService::class.java)
      .putExtra(TripService.EXTRA_TITLE, args.title)
      .putExtra(TripService.EXTRA_TEXT, args.text)
    try {
      ContextCompat.startForegroundService(activity, intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Não foi possível ligar o serviço da viagem.")
    }
  }

  @Command
  fun stop(invoke: Invoke) {
    activity.stopService(Intent(activity, TripService::class.java))
    NotificationManagerCompat.from(activity).cancel(LEAVE_NOTIFICATION_ID)
    invoke.resolve()
  }

  /** Liga ou desliga tela sempre acesa e o brilho escolhido para a janela (usado só durante a viagem). */
  @Command
  fun setScreenMode(invoke: Invoke) {
    val args = invoke.parseArgs(ScreenModeArgs::class.java)
    activity.runOnUiThread {
      if (args.keepAwake) {
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      } else {
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }
      val lp = activity.window.attributes
      lp.screenBrightness =
        if (args.highBrightness) args.brightness.coerceIn(20, 100) / 100f
        else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
      activity.window.attributes = lp
      invoke.resolve()
    }
  }

  /** Pede a permissão de notificações (Android 13+) e responde se foi dada. */
  @Command
  fun notificationPermission(invoke: Invoke) {
    if (canNotify()) {
      invoke.resolve(JSObject().put("granted", true))
    } else {
      requestPermissionForAlias(ALIAS_NOTIFICATIONS, invoke, "notificationPermissionResult")
    }
  }

  @PermissionCallback
  private fun notificationPermissionResult(invoke: Invoke) {
    invoke.resolve(JSObject().put("granted", getPermissionState(ALIAS_NOTIFICATIONS) == PermissionState.GRANTED))
  }

  /** Confere no Android 12+ se o domínio rotas.arqueirover.de está autorizado para abrir direto no app. */
  @Command
  fun linkHandlingEnabled(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 31) {
      invoke.resolve(JSObject().put("granted", true))
      return
    }
    val enabled = try {
      val mgr = activity.getSystemService(DomainVerificationManager::class.java)
      val state = mgr?.getDomainVerificationUserState(activity.packageName)
      val status = state?.hostToStateMap?.get("rotas.arqueirover.de")
      state?.isLinkHandlingAllowed == true &&
        (status == DomainVerificationUserState.DOMAIN_STATE_VERIFIED ||
          status == DomainVerificationUserState.DOMAIN_STATE_SELECTED)
    } catch (_: Exception) {
      false
    }
    invoke.resolve(JSObject().put("granted", enabled))
  }

  /** Abre a tela do Android "Abrir por padrão" deste app para autorizar links rotas.arqueirover.de. */
  @Command
  fun openLinkSettings(invoke: Invoke) {
    try {
      val action = if (Build.VERSION.SDK_INT >= 31) {
        Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS
      } else {
        Settings.ACTION_APPLICATION_DETAILS_SETTINGS
      }
      val intent = Intent(action, Uri.parse("package:" + activity.packageName))
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Não foi possível abrir as configurações do sistema.")
    }
  }

  @Command
  fun installApk(invoke: Invoke) {
    val args = invoke.parseArgs(InstallArgs::class.java)
    val file = File(args.path)
    val cache = activity.cacheDir.canonicalPath
    if (!file.isFile || !file.canonicalPath.startsWith(cache + File.separator) || !file.name.endsWith(".apk")) {
      invoke.reject("Arquivo de atualização inválido.")
      return
    }
    if (Build.VERSION.SDK_INT >= 26 && !activity.packageManager.canRequestPackageInstalls()) {
      val settings = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + activity.packageName))
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(settings)
      invoke.resolve(JSObject().put("granted", false))
      return
    }
    try {
      val uri = FileProvider.getUriForFile(activity, activity.packageName + ".fileprovider", file)
      val install = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(install)
      invoke.resolve(JSObject().put("granted", true))
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Não foi possível abrir o instalador.")
    }
  }

  /** Aviso em destaque (popup) com som padrão; tocar nele volta para o app. */
  @Command
  fun alert(invoke: Invoke) {
    val args = invoke.parseArgs(AlertArgs::class.java)
    if (!canNotify()) {
      invoke.resolve()
      return
    }
    ensureAlertChannel()
    val launch = activity.packageManager.getLaunchIntentForPackage(activity.packageName)
    val tap = launch?.let {
      PendingIntent.getActivity(activity, 1, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    val notification = NotificationCompat.Builder(activity, ALERT_CHANNEL_ID)
      .setContentTitle(args.title)
      .setContentText(args.text)
      .setSmallIcon(activity.applicationInfo.icon)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .setCategory(NotificationCompat.CATEGORY_NAVIGATION)
      .setAutoCancel(true)
      .setContentIntent(tap)
      .build()
    try {
      alertId = if (alertId >= 4398) 4300 else alertId + 1
      NotificationManagerCompat.from(activity).notify(alertId, notification)
      invoke.resolve()
    } catch (_: SecurityException) {
      invoke.resolve()
    }
  }

  /** Notificação interativa "Seguindo para a próxima parada?" com botões de confirmação. */
  @Command
  fun leaveAlert(invoke: Invoke) {
    val args = invoke.parseArgs(LeaveAlertArgs::class.java)
    if (!canNotify()) {
      invoke.resolve()
      return
    }
    ensureAlertChannel()
    val launch = activity.packageManager.getLaunchIntentForPackage(activity.packageName)
    val tap = launch?.let {
      PendingIntent.getActivity(activity, 2, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    val yesIntent = Intent(activity, LeaveActionReceiver::class.java).apply { action = ACTION_LEAVE_YES }
    val noIntent = Intent(activity, LeaveActionReceiver::class.java).apply { action = ACTION_LEAVE_NO }
    val yesPending = PendingIntent.getBroadcast(
      activity,
      10,
      yesIntent,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
    val noPending = PendingIntent.getBroadcast(
      activity,
      11,
      noIntent,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
    val notification = NotificationCompat.Builder(activity, ALERT_CHANNEL_ID)
      .setContentTitle(args.title)
      .setContentText(args.text)
      .setStyle(NotificationCompat.BigTextStyle().bigText(args.text))
      .setSmallIcon(activity.applicationInfo.icon)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .setCategory(NotificationCompat.CATEGORY_NAVIGATION)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setOngoing(false)
      .setAutoCancel(true)
      .setContentIntent(tap)
      .addAction(0, args.yesLabel, yesPending)
      .addAction(0, args.noLabel, noPending)
      .build()
    try {
      NotificationManagerCompat.from(activity).notify(LEAVE_NOTIFICATION_ID, notification)
      invoke.resolve()
    } catch (_: SecurityException) {
      invoke.resolve()
    }
  }

  @Command
  fun dismissLeaveAlert(invoke: Invoke) {
    NotificationManagerCompat.from(activity).cancel(LEAVE_NOTIFICATION_ID)
    invoke.resolve()
  }
}
