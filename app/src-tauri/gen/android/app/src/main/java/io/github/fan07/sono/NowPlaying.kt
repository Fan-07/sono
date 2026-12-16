package io.github.fan07.sono

// Keeps Sono playing like a music app should on a phone:
//  - a "now playing" notification with play/pause, previous and next, also on the lock screen
//    and in the quick settings media player (through a MediaSession)
//  - a foreground service while music plays, so Android doesn't stop Sono with the screen off
//  - pausing for phone calls and other apps (audio focus) and when headphones are unplugged
//  - headset and Bluetooth buttons
// The music itself is played by Sono's Rust engine; this only shows it and passes buttons back.

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ListenArgs {
  lateinit var channel: Channel
}

@InvokeArg
class NowPlayingArgs {
  var title: String? = null
  var artist: String? = null
  var album: String? = null
  var art: String? = null
  var duration: Double = 0.0
  var position: Double = 0.0
  var speed: Double = 1.0
  var playing: Boolean = false
}

/** What Sono's Rust side talks to. */
@TauriPlugin
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  /** Where button presses go: Sono's Rust side listens on this. */
  @Command
  fun listen(invoke: Invoke) {
    val args = invoke.parseArgs(ListenArgs::class.java)
    NowPlaying.channel = args.channel
    invoke.resolve()
  }

  /** What's playing now (title null: nothing). */
  @Command
  fun update(invoke: Invoke) {
    val args = invoke.parseArgs(NowPlayingArgs::class.java)
    try {
      NowPlaying.update(activity.applicationContext, args)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "couldn't show what's playing")
    }
  }
}

object NowPlaying {
  const val CHANNEL_ID = "playback"
  const val NOTIFICATION_ID = 7

  const val ACTION_TOGGLE = "io.github.fan07.sono.TOGGLE"
  const val ACTION_NEXT = "io.github.fan07.sono.NEXT"
  const val ACTION_PREV = "io.github.fan07.sono.PREV"

  @Volatile var channel: Channel? = null
  @Volatile var service: PlaybackService? = null

  private var session: MediaSession? = null
  private var current = NowPlayingArgs()
  private var hasTrack = false
  private var artPath: String? = null
  private var artBitmap: Bitmap? = null

  private var focus: AudioFocusRequest? = null
  private var resumeAfterFocus = false
  private var noisyRegistered = false
  private var wakeLock: PowerManager.WakeLock? = null

  /** Tell Sono's Rust side about a button press. */
  fun send(cmd: String, position: Double = 0.0) {
    val data = JSObject()
    data.put("cmd", cmd)
    data.put("position", position)
    try {
      channel?.send(data)
    } catch (_: Exception) {
    }
  }

  @Synchronized
  fun update(ctx: Context, args: NowPlayingArgs) {
    current = args
    hasTrack = args.title != null
    val s = session(ctx)

    if (!hasTrack) {
      s.isActive = false
      stopService(ctx)
      loseFocus(ctx)
      return
    }

    if (args.art != artPath) {
      artPath = args.art
      artBitmap = args.art?.let { path -> try { BitmapFactory.decodeFile(path) } catch (_: Exception) { null } }
    }
    val meta = MediaMetadata.Builder()
      .putString(MediaMetadata.METADATA_KEY_TITLE, args.title)
      .putString(MediaMetadata.METADATA_KEY_ARTIST, args.artist ?: "")
      .putString(MediaMetadata.METADATA_KEY_ALBUM, args.album ?: "")
      .putLong(MediaMetadata.METADATA_KEY_DURATION, (args.duration * 1000).toLong())
    artBitmap?.let { meta.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) }
    s.setMetadata(meta.build())

    val state = if (args.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
    s.setPlaybackState(
      PlaybackState.Builder()
        .setActions(
          PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or
            PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_STOP
        )
        .setState(state, (args.position * 1000).toLong(), if (args.playing) args.speed.toFloat() else 0f, SystemClock.elapsedRealtime())
        .build()
    )
    s.isActive = true

    if (args.playing) {
      gainFocus(ctx)
      holdAwake(ctx, true)
      listenForUnplug(ctx, true)
    } else {
      holdAwake(ctx, false)
      listenForUnplug(ctx, false)
    }

    val svc = service
    if (svc == null) {
      if (args.playing) startService(ctx)
    } else {
      svc.show(args.playing)
    }
  }

  fun session(ctx: Context): MediaSession {
    session?.let { return it }
    val s = MediaSession(ctx, "Sono")
    s.setCallback(object : MediaSession.Callback() {
      override fun onPlay() = send("play")
      override fun onPause() = send("pause")
      override fun onStop() = send("pause")
      override fun onSkipToNext() = send("next")
      override fun onSkipToPrevious() = send("prev")
      override fun onSeekTo(pos: Long) = send("seek", pos / 1000.0)
    })
    val open = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)
    if (open != null) {
      s.setSessionActivity(PendingIntent.getActivity(ctx, 0, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
    }
    session = s
    return s
  }

  /** The notification: cover, title, artist and the three buttons. */
  fun notification(ctx: Context): Notification {
    val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (nm.getNotificationChannel(CHANNEL_ID) == null) {
      val ch = NotificationChannel(CHANNEL_ID, "Now playing", NotificationManager.IMPORTANCE_LOW)
      ch.description = "What Sono is playing, with play and pause"
      ch.setShowBadge(false)
      nm.createNotificationChannel(ch)
    }
    val s = session(ctx)
    val playing = current.playing
    fun action(icon: Int, label: String, act: String, req: Int): Notification.Action {
      val intent = Intent(ctx, PlaybackService::class.java).setAction(act)
      val pi = PendingIntent.getService(ctx, req, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
      return Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(ctx, icon), label, pi).build()
    }
    val b = Notification.Builder(ctx, CHANNEL_ID)
      .setSmallIcon(R.drawable.ic_stat_sono)
      .setContentTitle(current.title ?: "Sono")
      .setContentText(listOfNotNull(current.artist?.takeIf { it.isNotEmpty() }, current.album?.takeIf { it.isNotEmpty() }).joinToString(" · "))
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setOngoing(playing)
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .addAction(action(android.R.drawable.ic_media_previous, "Previous", ACTION_PREV, 1))
      .addAction(
        if (playing) action(android.R.drawable.ic_media_pause, "Pause", ACTION_TOGGLE, 2)
        else action(android.R.drawable.ic_media_play, "Play", ACTION_TOGGLE, 2)
      )
      .addAction(action(android.R.drawable.ic_media_next, "Next", ACTION_NEXT, 3))
      .setStyle(Notification.MediaStyle().setMediaSession(s.sessionToken).setShowActionsInCompactView(0, 1, 2))
    artBitmap?.let { b.setLargeIcon(it) }
    s.controller.sessionActivity?.let { b.setContentIntent(it) }
    return b.build()
  }

  private fun startService(ctx: Context) {
    try {
      ctx.startForegroundService(Intent(ctx, PlaybackService::class.java))
    } catch (_: Exception) {
      // Android refuses to start it from the background; the next play from the app will
    }
  }

  private fun stopService(ctx: Context) {
    service?.stopSelf()
    service = null
    val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    nm.cancel(NOTIFICATION_ID)
    holdAwake(ctx, false)
    listenForUnplug(ctx, false)
  }

  // ------------------------------------------------------------------ audio focus

  private val focusListener = AudioManager.OnAudioFocusChangeListener { change ->
    when (change) {
      AudioManager.AUDIOFOCUS_LOSS -> {
        // another app is playing now: stop for good
        resumeAfterFocus = false
        focus = null
        send("pause")
      }
      AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
        // a call or a voice message: pause, and carry on after
        resumeAfterFocus = current.playing
        send("pause")
      }
      AudioManager.AUDIOFOCUS_GAIN -> {
        if (resumeAfterFocus) send("play")
        resumeAfterFocus = false
      }
      // a navigation voice: Android turns Sono down by itself
      else -> {}
    }
  }

  private fun gainFocus(ctx: Context) {
    if (focus != null) return
    val am = ctx.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    val req = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
      .setAudioAttributes(
        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
      )
      .setOnAudioFocusChangeListener(focusListener)
      .build()
    if (am.requestAudioFocus(req) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) focus = req
  }

  private fun loseFocus(ctx: Context) {
    val req = focus ?: return
    val am = ctx.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    am.abandonAudioFocusRequest(req)
    focus = null
  }

  // ------------------------------------------------------------------ headphones unplugged

  private val noisy = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) send("pause")
    }
  }

  private fun listenForUnplug(ctx: Context, on: Boolean) {
    if (on == noisyRegistered) return
    try {
      if (on) {
        val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= 33) ctx.registerReceiver(noisy, filter, Context.RECEIVER_NOT_EXPORTED)
        else ctx.registerReceiver(noisy, filter)
      } else {
        ctx.unregisterReceiver(noisy)
      }
      noisyRegistered = on
    } catch (_: Exception) {
    }
  }

  // ------------------------------------------------------------------ keep the CPU awake while playing

  private fun holdAwake(ctx: Context, on: Boolean) {
    if (on) {
      val wl = wakeLock ?: (ctx.getSystemService(Context.POWER_SERVICE) as PowerManager)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "sono:playback").also { it.setReferenceCounted(false); wakeLock = it }
      // renewed on every update while playing; lapses by itself if Sono ever stops telling
      wl.acquire(10 * 60 * 1000L)
    } else {
      wakeLock?.let { if (it.isHeld) it.release() }
    }
  }
}

/** Keeps Sono alive while it plays, and owns the notification. */
class PlaybackService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    NowPlaying.service = this
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      NowPlaying.ACTION_TOGGLE -> NowPlaying.send("toggle")
      NowPlaying.ACTION_NEXT -> NowPlaying.send("next")
      NowPlaying.ACTION_PREV -> NowPlaying.send("prev")
    }
    show(true)
    return START_NOT_STICKY
  }

  /** Foreground (can't be swiped away, keeps Sono running) while playing; a normal
   *  notification that can be swiped away while paused. */
  fun show(playing: Boolean) {
    val n = NowPlaying.notification(this)
    try {
      if (playing) {
        if (Build.VERSION.SDK_INT >= 29) {
          startForeground(NowPlaying.NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
          startForeground(NowPlaying.NOTIFICATION_ID, n)
        }
      } else {
        stopForeground(STOP_FOREGROUND_DETACH)
        (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(NowPlaying.NOTIFICATION_ID, n)
      }
    } catch (_: Exception) {
      (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(NowPlaying.NOTIFICATION_ID, n)
    }
  }

  /** Sono was swiped out of the recent apps: stop the music with it. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    NowPlaying.send("pause")
    stopForeground(STOP_FOREGROUND_REMOVE)
    stopSelf()
    super.onTaskRemoved(rootIntent)
  }

  override fun onDestroy() {
    if (NowPlaying.service === this) NowPlaying.service = null
    super.onDestroy()
  }
}
