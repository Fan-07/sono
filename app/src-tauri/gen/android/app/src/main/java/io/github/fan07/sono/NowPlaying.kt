package io.github.fan07.sono

// Keeps Sono playing like a music app should on a phone:
//  - a "now playing" notification with play/pause, previous and next, also on the lock screen
//    and in the quick settings media player (through a MediaSession)
//  - a foreground service while music plays, so Android doesn't stop Sono with the screen off
//  - fading out for phone calls and other apps, and back in after (audio focus), and pausing
//    when headphones are unplugged
//  - headset and Bluetooth buttons
// The music itself is played by Sono's Rust engine; this only shows it and passes buttons back.

import android.app.Activity
import android.app.KeyguardManager
import android.graphics.Color
import android.net.Uri
import android.view.WindowManager
import android.webkit.WebView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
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
import android.media.AudioPlaybackConfiguration
import android.media.MediaMetadata
import android.util.Log
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.Looper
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

/** How loud the music is right now, 0 to 1: bass, voices, highs. */
@InvokeArg
class WaveArgs {
  var low: Float = 0f
  var mid: Float = 0f
  var high: Float = 0f
}

@InvokeArg
class WaveSettingArgs {
  /** null: just asking. */
  var on: Boolean? = null
}

@InvokeArg
class AddWidgetArgs {
  var which: String = "player"
}

@InvokeArg
class BarsArgs {
  var background: String = "#000000"
  var dark: Boolean = true
}

@InvokeArg
class ImmersiveArgs {
  var on: Boolean = false
}

/** What Sono's Rust side talks to. */
@TauriPlugin
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  /** Where button presses go: Sono's Rust side listens on this. */
  @Command
  fun listen(invoke: Invoke) {
    val args = invoke.parseArgs(ListenArgs::class.java)
    NowPlaying.channel = args.channel
    NowPlaying.flushOpened()
    Widgets.redraw(activity.applicationContext) // their buttons work without opening Sono from now on
    invoke.resolve()
  }

  /** When this copy of Sono was installed, and last updated: how a new install is told from an
   *  update, also when Android has put old data back from its backup. */
  @Command
  fun installTimes(invoke: Invoke) {
    try {
      val info = activity.packageManager.getPackageInfo(activity.packageName, 0)
      invoke.resolve(JSObject().apply {
        put("first", info.firstInstallTime)
        put("last", info.lastUpdateTime)
      })
    } catch (e: Exception) {
      invoke.reject(e.message ?: "no install times")
    }
  }

  // ---------------------------------------------------------------- "Open with Sono" and sharing to Sono

  override fun load(webView: WebView) {
    handleIntent(activity.intent)
  }

  override fun onNewIntent(intent: Intent) {
    handleIntent(intent)
  }

  private fun handleIntent(intent: Intent?) {
    if (intent == null) return
    if (intent.action == Widgets.ACTION_PLAY) {
      // a widget's play button, while Sono wasn't running
      intent.action = Intent.ACTION_MAIN
      NowPlaying.resume()
      return
    }
    val uri: Uri? = when (intent.action) {
      Intent.ACTION_VIEW -> intent.data
      Intent.ACTION_SEND ->
        if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        else @Suppress("DEPRECATION") intent.getParcelableExtra(Intent.EXTRA_STREAM)
      else -> null
    }
    if (uri != null) {
      // handled once: don't open it again if Android hands the same intent back later
      intent.action = Intent.ACTION_MAIN
      NowPlaying.opened(uri.toString())
    }
  }

  // ---------------------------------------------------------------- the bars around Sono

  /** Colour behind the status and navigation bars, and dark or light icons on them. */
  @Command
  fun bars(invoke: Invoke) {
    val args = invoke.parseArgs(BarsArgs::class.java)
    activity.runOnUiThread {
      try {
        activity.window.decorView.setBackgroundColor(Color.parseColor(args.background))
        val c = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        c.isAppearanceLightStatusBars = !args.dark
        c.isAppearanceLightNavigationBars = !args.dark
      } catch (_: Exception) {
      }
    }
    invoke.resolve()
  }

  /** The fullscreen visualizer: hide the bars and keep the screen on. */
  @Command
  fun immersive(invoke: Invoke) {
    val args = invoke.parseArgs(ImmersiveArgs::class.java)
    activity.runOnUiThread {
      val c = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
      if (args.on) {
        c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        c.hide(WindowInsetsCompat.Type.systemBars())
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      } else {
        c.show(WindowInsetsCompat.Type.systemBars())
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }
    }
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

  /** The music moved on: move the wave with it. */
  @Command
  fun wave(invoke: Invoke) {
    val args = invoke.parseArgs(WaveArgs::class.java)
    val out = JSObject()
    out.put("on", false)
    try {
      // (Sono in front and nothing pulled down over it: Android's player can't be seen)
      out.put("on", NowPlaying.wave(activity.applicationContext, Loudness(args.low, args.mid, args.high), activity.hasWindowFocus()))
    } catch (e: Exception) {
      Log.w("Sono", "no wave: $e")
    }
    invoke.resolve(out)
  }

  /** The music has a beat. */
  @Command
  fun beat(invoke: Invoke) {
    try {
      NowPlaying.beat(activity.applicationContext)
    } catch (e: Exception) {
      Log.w("Sono", "missed a beat: $e")
    }
    invoke.resolve()
  }

  /** Asks the home screen to add a widget (Settings): it shows its own "add this?" box. */
  @Command
  fun addWidget(invoke: Invoke) {
    val args = invoke.parseArgs(AddWidgetArgs::class.java)
    val out = JSObject()
    out.put("on", Widgets.ask(activity, Kind.values().first { it.id == args.which }))
    invoke.resolve(out)
  }

  /** Whether Android's player shows the wave (Settings). */
  @Command
  fun waveSetting(invoke: Invoke) {
    val args = invoke.parseArgs(WaveSettingArgs::class.java)
    val ctx = activity.applicationContext
    args.on?.let { NowPlaying.setWave(ctx, it) }
    val out = JSObject()
    out.put("on", NowPlaying.waveOn(ctx))
    invoke.resolve(out)
  }
}

object NowPlaying {
  const val CHANNEL_ID = "playback"
  const val NOTIFICATION_ID = 7

  const val ACTION_TOGGLE = "io.github.fan07.sono.TOGGLE"
  const val ACTION_NEXT = "io.github.fan07.sono.NEXT"
  const val ACTION_PREV = "io.github.fan07.sono.PREV"
  const val ACTION_SEEK = "io.github.fan07.sono.SEEK"

  @Volatile var channel: Channel? = null
  @Volatile var service: PlaybackService? = null

  private var session: MediaSession? = null
  private var current = NowPlayingArgs()
  private var hasTrack = false
  private var artPath: String? = null
  private var artBitmap: Bitmap? = null
  private var artColors = CoverColors.PLAIN
  /** What Android's player gets as the cover: the cover with the wave on it. */
  private var shownArt: Bitmap? = null
  /** That picture without the wave, kept so only the wave is drawn again each time. */
  private var artBack: Bitmap? = null
  private var shownPlaying: Boolean? = null
  private var loud = Loudness.USUAL
  private var waveAt = 0f
  /** How the picture leans, and where to: a new direction on every beat, left, up, right, down. */
  private var lean = 0f
  private var nod = 0f
  private var beats = 0
  private var beatAt = 0L
  private var widgetsAt = 0L

  private var focus: AudioFocusRequest? = null
  private var resumeAfterFocus = false
  private var noisyRegistered = false
  private var wakeLock: PowerManager.WakeLock? = null

  /** A file opened with Sono (or shared to it) before Sono was listening. */
  private var pendingOpen: String? = null

  fun opened(uri: String) {
    val ch = channel
    if (ch == null) {
      pendingOpen = uri
      return
    }
    val data = JSObject()
    data.put("cmd", "open")
    data.put("uri", uri)
    try {
      ch.send(data)
    } catch (_: Exception) {
    }
  }

  fun flushOpened() {
    pendingOpen?.let { pendingOpen = null; opened(it) }
    if (pendingResume) resume()
  }

  /** Play was pressed on a widget before Sono was listening. */
  private var pendingResume = false

  /** Carry on with the last song. */
  fun resume() {
    pendingResume = channel == null
    if (!pendingResume) send("resume")
  }

  /** A widget's play/pause button. */
  fun pressedPlay(ctx: Context) {
    // Android only lets Sono start playing from the background right after a press, so take
    // the notification back now instead of when the music has started
    if (hasTrack && !current.playing) startService(ctx)
    send("toggle")
  }

  /** A tap on a widget's slider, 0 to 1 along the song. */
  fun pressedSlider(ctx: Context, to: Float) {
    if (!hasTrack || current.duration <= 0) return
    val position = to * current.duration
    send("seek", position)
    Widgets.at(ctx, position, current.duration, current.speed, current.playing) // (don't wait to hear it back)
  }

  /** Tell Sono's Rust side about a button press. */
  fun send(cmd: String, position: Double = 0.0) {
    Log.i("Sono", "button: $cmd" + (if (channel == null) " (Sono isn't listening yet)" else ""))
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
      shownArt = null
      shownPlaying = null
      widgetsShow = null
      Widgets.rest(ctx)
      s.isActive = false
      stopService(ctx)
      loseFocus(ctx)
      return
    }

    var redraw = shownArt == null || shownPlaying != args.playing
    if (args.art != artPath) {
      artPath = args.art
      artBitmap = args.art?.let { path -> try { BitmapFactory.decodeFile(path) } catch (_: Exception) { null } }
      artColors = CoverColors.from(artBitmap)
      artBack = null
      loud = Loudness.USUAL
      redraw = true
    }
    if (redraw) paintArt(ctx)
    val about = listOf(args.title, args.artist, args.art, args.playing)
    if (about != widgetsShow) {
      widgetsShow = about
      widgetsAt = SystemClock.elapsedRealtime()
      Widgets.show(ctx, WidgetSong(args.title, args.artist ?: "", artBitmap, args.playing))
    }
    Widgets.at(ctx, args.position, args.duration, args.speed, args.playing)
    s.setMetadata(metadata())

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
      countAlone(ctx)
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
      // (kept running while it waits to come back: Android would freeze it otherwise)
      svc.show(args.playing || waiting || resumeAfterFocus)
    }
  }

  private var widgetsShow: List<Any?>? = null

  private fun metadata(): MediaMetadata {
    val meta = MediaMetadata.Builder()
      .putString(MediaMetadata.METADATA_KEY_TITLE, current.title)
      .putString(MediaMetadata.METADATA_KEY_ARTIST, current.artist ?: "")
      .putString(MediaMetadata.METADATA_KEY_ALBUM, current.album ?: "")
      .putLong(MediaMetadata.METADATA_KEY_DURATION, if (current.duration > 0) (current.duration * 1000).toLong() else -1L) // (-1: radio, no length)
    shownArt?.let { meta.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) }
    return meta.build()
  }

  // ------------------------------------------------------------------ the wave
  // Android draws the player in the notification shade and on the lock screen itself; an app
  // only hands it a cover, a name and buttons. So the wave is painted onto the cover, and the
  // cover is swapped twice a second while somebody could be looking. Android fades from
  // one to the next, which is what makes it move.

  private fun prefs(ctx: Context) = ctx.getSharedPreferences("sono-player", Context.MODE_PRIVATE)
  fun waveOn(ctx: Context) = prefs(ctx).getBoolean("wave", true)

  @Synchronized
  fun setWave(ctx: Context, on: Boolean) {
    if (on == waveOn(ctx)) return
    prefs(ctx).edit().putBoolean("wave", on).apply()
    if (hasTrack) {
      paintArt(ctx)
      swapArt(ctx)
    }
  }

  private fun paintArt(ctx: Context) {
    shownPlaying = current.playing
    shownArt = if (!waveOn(ctx)) artBitmap else {
      val back = artBack ?: WavePaint.background(artBitmap, artColors, artSize(ctx)).also { artBack = it }
      WavePaint.onCover(back, artColors, if (current.playing) loud else Loudness.CALM, waveAt, if (current.playing) lean else 0f, if (current.playing) nod else 0f)
    }
  }

  /** As sharp as Android shows it: it makes anything over 320 dp smaller, and most phones
   *  stretch it across the whole player. */
  private fun artSize(ctx: Context) = (320 * ctx.resources.displayMetrics.density).toInt().coerceIn(480, 960)

  private fun swapArt(ctx: Context) {
    session(ctx).setMetadata(metadata())
    if (service != null) (ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(NOTIFICATION_ID, notification(ctx))
  }

  /** The music has a beat. Only told while [wave] says somebody could be looking. */
  @Synchronized
  fun beat(ctx: Context) {
    val t = SystemClock.elapsedRealtime()
    if (!hasTrack || !current.playing || t - beatAt < 700) return
    beatAt = t
    beats++
    val locked = (ctx.getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager).isKeyguardLocked
    if (!locked && Widgets.any(ctx) && Widgets.beat(ctx)) widgetsAt = t
  }

  /** Twice a second while music plays. True: somebody could be looking, so beats matter too. */
  @Synchronized
  fun wave(ctx: Context, now: Loudness, sonoInFront: Boolean): Boolean {
    if (!hasTrack || !current.playing) return false
    loud = now
    val power = ctx.getSystemService(Context.POWER_SERVICE) as PowerManager
    if (!power.isInteractive || sonoInFront) return false
    if (power.isPowerSaveMode) {
      // no wave then, but the widgets' slider still says where the song is
      if (SystemClock.elapsedRealtime() - widgetsAt > 10_000 && Widgets.any(ctx)) {
        widgetsAt = SystemClock.elapsedRealtime()
        Widgets.calm(ctx)
      }
      return false
    }
    waveAt = (waveAt + 0.045f) % 1f // small steps: Android's fade between them then looks like flowing
    // Android fades from one picture to the next, so the way to a new direction is a few small
    // steps: one big one would show the cover twice
    val still = SystemClock.elapsedRealtime() - beatAt > 4_000
    lean += ((if (still) 0f else floatArrayOf(-1.8f, 0f, 1.8f, 0f)[beats % 4]) - lean) * 0.5f
    nod += ((if (still) 0f else floatArrayOf(0f, -0.014f, 0f, 0.014f)[beats % 4]) - nod) * 0.5f
    if (service != null && waveOn(ctx)) {
      paintArt(ctx)
      swapArt(ctx)
    }
    val t = SystemClock.elapsedRealtime()
    val locked = (ctx.getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager).isKeyguardLocked
    if (!locked && t - widgetsAt > Widgets.followEvery && Widgets.any(ctx)) {
      widgetsAt = t
      Widgets.follow(ctx, now)
    }
    return true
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
    }, Handler(Looper.getMainLooper())) // whichever thread asked first, buttons arrive on the main one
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
    shownArt?.let { b.setLargeIcon(it) }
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

  /** Turned down under a short sound (a direction, a notification). */
  private var ducked = false

  private val focusListener = AudioManager.OnAudioFocusChangeListener { change ->
    Log.i("Sono", "audio focus: $change")
    when (change) {
      AudioManager.AUDIOFOCUS_LOSS -> {
        // another app is playing now: fade out, and come back only if it was a short clip
        val was = current.playing
        resumeAfterFocus = false
        ducked = false
        focus = null
        send("fadeout")
        if (was) waitForQuiet()
      }
      AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
        // a call or a voice message: fade out, and carry on after
        resumeAfterFocus = current.playing || resumeAfterFocus
        ducked = false
        send("fadeout")
      }
      AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
        ducked = true
        send("duck")
      }
      AudioManager.AUDIOFOCUS_GAIN -> {
        if (ducked) send("unduck")
        if (resumeAfterFocus) send("fadein")
        ducked = false
        resumeAfterFocus = false
      }
    }
  }

  private fun gainFocus(ctx: Context) {
    stopWaiting(false)
    if (focus != null) return
    val am = ctx.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    val req = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
      .setAudioAttributes(
        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
      )
      // Android would turn Sono down for short sounds by itself, but not every kind of player:
      // asking to be told instead means Sono always does it, with its own fade
      .setWillPauseWhenDucked(true)
      .setOnAudioFocusChangeListener(focusListener, main)
      .build()
    if (am.requestAudioFocus(req) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) focus = req
  }

  // Apps that play a clip often take the sound over "for good", so Android never says when
  // they're done. Sono watches how many players are going: once it's back to as many as when
  // only Sono played, and it didn't take long, the music comes back. After a longer while
  // (you're watching a film, or using another music app) it stays off until you press play.

  private const val SHORT_CLIP_MS = 60_000L
  private const val QUIET_MS = 1_500L
  private val main = Handler(Looper.getMainLooper())
  private var audio: AudioManager? = null
  private var playersAlone = Int.MAX_VALUE
  @Volatile private var waiting = false
  private var othersHeard = false

  private fun players(): Int = audio?.activePlaybackConfigurations?.count {
    val usage = it.audioAttributes.usage
    usage == AudioAttributes.USAGE_MEDIA || usage == AudioAttributes.USAGE_GAME || usage == AudioAttributes.USAGE_UNKNOWN
  } ?: 0

  /** How many players there are with only Sono playing (looked at while it has the sound). */
  private fun countAlone(ctx: Context) {
    if (audio == null) audio = ctx.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    if (focus != null) playersAlone = minOf(playersAlone, players())
  }

  private val giveUp = Runnable { stopWaiting() }
  private val comeBack = Runnable {
    val ctx = service
    if (waiting && !current.playing && ctx != null && audio?.mode == AudioManager.MODE_NORMAL) {
      // (the sound first: until it's Sono's again, Android keeps Sono muted)
      gainFocus(ctx)
      if (focus != null) send("fadein") else ctx.show(false)
    }
  }
  private val playersChanged = object : AudioManager.AudioPlaybackCallback() {
    override fun onPlaybackConfigChanged(configs: MutableList<AudioPlaybackConfiguration>?) = lookForQuiet()
  }

  private fun lookForQuiet() {
    main.removeCallbacks(comeBack)
    if (!waiting) return
    if (players() > playersAlone) othersHeard = true
    else if (othersHeard) main.postDelayed(comeBack, QUIET_MS)
  }

  private fun waitForQuiet() {
    val am = audio ?: return
    if (waiting || playersAlone == Int.MAX_VALUE) return
    waiting = true
    othersHeard = false
    am.registerAudioPlaybackCallback(playersChanged, main)
    main.postDelayed(giveUp, SHORT_CLIP_MS)
    lookForQuiet()
  }

  private fun stopWaiting(dismiss: Boolean = true) {
    if (!waiting) return
    waiting = false
    playersAlone = Int.MAX_VALUE
    main.removeCallbacks(giveUp)
    main.removeCallbacks(comeBack)
    audio?.unregisterAudioPlaybackCallback(playersChanged)
    if (dismiss && !current.playing) service?.show(false)
  }

  private fun loseFocus(ctx: Context) {
    stopWaiting()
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
    Widgets.rest(applicationContext)
    stopForeground(STOP_FOREGROUND_REMOVE)
    stopSelf()
    super.onTaskRemoved(rootIntent)
  }

  override fun onDestroy() {
    if (NowPlaying.service === this) NowPlaying.service = null
    super.onDestroy()
  }
}
