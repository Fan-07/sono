package io.github.fan07.sono

// Sono on the home screen. Three widgets:
//  - Player: cover, song, buttons and a slider; one row, or a bigger player when it's made taller
//  - Cover: the cover itself, with a play button
//  - Black and white: the player again, all of it in soft grays
// All have Sono's wave. A widget can't draw by itself, so Sono hands the launcher the wave's
// three hills as long strips, and the launcher slides them along (res/anim/widget_wave_*.xml).
// While music plays Sono only tells it, every 2.5 seconds, which hills should be tall and where
// the song is. Android sends the whole widget again each time, pictures included, so the hills
// are files of Sono's (scripts/make-widget-wave.py) and only the cover is a picture.
// They also sway slowly: a widget can't be animated from outside, but switching
// a view "on" or "off" can set off an animation it brought along (res/animator-v31).
// Before Android 12 a widget couldn't round off moving things or change their height: there it's
// one loop of the wave as a few pictures that the launcher flips through.

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.util.TypedValue
import android.view.View
import android.widget.RemoteViews
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** What the widgets show. Kept on disk too, so they still show the last song after a restart. */
class WidgetSong(val title: String?, val artist: String, val cover: Bitmap?, val playing: Boolean)

/** The widgets there are; `id` is what Settings calls them. */
enum class Kind(val id: String, val of: Class<out SonoWidget>) {
  PLAYER("player", PlayerWidget::class.java),
  COVER("cover", CoverWidget::class.java),
  MONO("mono", MonoWidget::class.java),
}

object Widgets {
  /** Opens Sono and carries on with the last song. */
  const val ACTION_PLAY = "io.github.fan07.sono.PLAY"

  private const val FRAMES = 24
  private const val CORNER = 24f // dp, like widget_card.xml
  /** How much memory one widget's pictures may take. Android refuses more than about 1.5
   *  screens of it, and small or old phones have small screens: then this shrinks until it fits. */
  private var pictureBytes = 8_000_000

  private val worker = Executors.newSingleThreadExecutor { r -> Thread(r, "sono-widgets").also { it.isDaemon = true } }
  private val waiting = AtomicBoolean(false)

  @Volatile private var song: WidgetSong? = null
  @Volatile private var loud = Loudness.USUAL
  /** Which of the three hills are tall now: the ones the music has more of than it usually does. */
  private val tall = booleanArrayOf(true, true, true)
  private val usual = floatArrayOf(0.5f, 0.4f, 0.3f)
  /** The widgets there are, and the layout each one has now. */
  private val shown = HashMap<Int, Int>()
  private val slides = Build.VERSION.SDK_INT >= 31
  private var colorsFor: Bitmap? = null
  private var colors = CoverColors.PLAIN

  /** Where the song was at a moment (`since`, elapsedRealtime), all in milliseconds. */
  private class Where(val position: Double, val duration: Double, val speed: Double, val since: Long)
  @Volatile private var where = Where(0.0, 0.0, 0.0, 0L)

  /** Where the song is now, 0 to 1. */
  private fun played(): Float {
    val w = where
    if (w.duration <= 0) return 0f
    return ((w.position + (SystemClock.elapsedRealtime() - w.since) * w.speed) / w.duration).toFloat().coerceIn(0f, 1f)
  }

  /** Sono says where the song is, in seconds. Between two of these the slider counts along by
   *  itself, so the widgets only need to hear about it when it's somewhere unexpected. */
  fun at(ctx: Context, position: Double, duration: Double, speed: Double, playing: Boolean) {
    val before = played()
    val old = where
    where = Where(position * 1000, duration * 1000, if (playing) speed else 0.0, SystemClock.elapsedRealtime())
    if (old.duration != where.duration || abs(played() - before) * where.duration > 1500) slide(ctx)
  }

  private fun slider(v: RemoteViews) = v.setProgressBar(R.id.widget_progress, 1000, (played() * 1000).toInt(), false)

  // How a widget leans. Every direction is two halves, each switched to one side or the other:
  // together they tilt it, against each other it's straight.
  private class Pose(val sideA: Boolean, val sideB: Boolean, val nodA: Boolean, val nodB: Boolean, val room: Boolean)
  private val straight = Pose(true, true, true, true, true)
  // While music plays it sways: from side to side, and up and down half a swing later. Each way
  // takes two [followEvery] and eases in and out (res/animator-v31), and only one of the two
  // turns round at a time, while the other is at its fastest. So it's always on its way
  // somewhere, in one slow round movement, and never stops or snaps.
  private val poses = arrayOf(
    Pose(true, false, false, true, false), // left, coming from up
    Pose(true, false, true, false, false), // down
    Pose(false, true, true, false, false), // right
    Pose(false, true, false, true, false), // up
  )
  @Volatile private var pose = straight
  private var turn = 0

  private fun lean(v: RemoteViews, p: Pose) {
    v.setBoolean(R.id.widget_side_a, "setEnabled", p.sideA)
    v.setBoolean(R.id.widget_side_b, "setEnabled", p.sideB)
    v.setBoolean(R.id.widget_nod_a, "setEnabled", p.nodA)
    v.setBoolean(R.id.widget_nod_b, "setEnabled", p.nodB)
    v.setBoolean(R.id.widget_room, "setEnabled", p.room)
  }

  /** On to the next of [poses]. */
  private fun sway(ctx: Context) {
    // (someone who turned animations off on their phone doesn't want this either)
    val still = Settings.Global.getFloat(ctx.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    turn = (turn + 1) % poses.size
    pose = if (still) straight else poses[turn]
  }

  /** Straight again, and only the slider goes on. */
  fun calm(ctx: Context) {
    pose = straight
    slide(ctx)
  }

  /** Moves only the slider. */
  fun slide(ctx: Context) = worker.execute {
    nudge(ctx) {
      slider(it)
      if (slides) lean(it, pose)
    }
  }

  /** Changes something small on every widget, and leaves the rest as it is. */
  private fun nudge(ctx: Context, change: (RemoteViews) -> Unit) {
    val wm = AppWidgetManager.getInstance(ctx) ?: return
    try {
      // (Android adds this to what the widget already had and hands the launcher all of it
      // again, so the wave has to be a "stable" view: see build)
      for ((id, layout) in shown) {
        val v = RemoteViews(ctx.packageName, layout)
        change(v)
        wm.partiallyUpdateAppWidget(id, v)
      }
    } catch (e: Exception) {
      Log.w("Sono", "the widgets can't follow: $e")
    }
  }

  /** The places to tap along the slider. */
  private val spots = intArrayOf(
    R.id.widget_t0, R.id.widget_t1, R.id.widget_t2, R.id.widget_t3, R.id.widget_t4,
    R.id.widget_t5, R.id.widget_t6, R.id.widget_t7, R.id.widget_t8, R.id.widget_t9,
    R.id.widget_t10, R.id.widget_t11, R.id.widget_t12, R.id.widget_t13, R.id.widget_t14,
    R.id.widget_t15, R.id.widget_t16, R.id.widget_t17, R.id.widget_t18, R.id.widget_t19,
    R.id.widget_t20, R.id.widget_t21, R.id.widget_t22, R.id.widget_t23, R.id.widget_t24,
    R.id.widget_t25, R.id.widget_t26, R.id.widget_t27, R.id.widget_t28, R.id.widget_t29,
    R.id.widget_t30, R.id.widget_t31, R.id.widget_t32, R.id.widget_t33, R.id.widget_t34,
    R.id.widget_t35, R.id.widget_t36, R.id.widget_t37, R.id.widget_t38, R.id.widget_t39,
  )

  private val frameIds = intArrayOf(
    R.id.widget_f0, R.id.widget_f1, R.id.widget_f2, R.id.widget_f3, R.id.widget_f4, R.id.widget_f5,
    R.id.widget_f6, R.id.widget_f7, R.id.widget_f8, R.id.widget_f9, R.id.widget_f10, R.id.widget_f11,
    R.id.widget_f12, R.id.widget_f13, R.id.widget_f14, R.id.widget_f15, R.id.widget_f16, R.id.widget_f17,
    R.id.widget_f18, R.id.widget_f19, R.id.widget_f20, R.id.widget_f21, R.id.widget_f22, R.id.widget_f23,
  )

  /** A new song, or it was paused or carried on. */
  fun show(ctx: Context, now: WidgetSong) {
    val before = song
    song = now
    if (before == null || before.title != now.title || before.artist != now.artist || before.cover !== now.cover) {
      loud = Loudness.USUAL
      worker.execute { save(ctx, now) }
    }
    redraw(ctx)
  }

  /** Every [followEvery] while music plays, with how loud it is: the next bit of all that moves. */
  fun follow(ctx: Context, now: Loudness) {
    loud = now
    if (!slides) {
      redraw(ctx)
      return
    }
    worker.execute {
      if (song?.playing != true) return@execute
      listen(now)
      sway(ctx)
      nudge(ctx) {
        lean(it, pose)
        hills(it)
        slider(it)
      }
    }
  }

  /** How often to call [follow]. */
  val followEvery = if (slides) 2_400L else 10_000L

  private fun listen(now: Loudness) {
    for ((i, l) in floatArrayOf(now.low, now.mid, now.high).withIndex()) {
      tall[i] = l > max(usual[i], 0.2f)
      usual[i] += (l - usual[i]) * 0.15f
    }
  }

  private val strips = intArrayOf(R.id.widget_s0, R.id.widget_s1, R.id.widget_s2)
  private val hills = intArrayOf(R.id.widget_l0, R.id.widget_l1, R.id.widget_l2)

  private fun hills(v: RemoteViews) {
    for (i in hills.indices) v.setBoolean(hills[i], "setEnabled", tall[i])
  }

  fun any(ctx: Context): Boolean = Kind.values().any { ids(ctx, it.of).isNotEmpty() }

  private fun ids(ctx: Context, of: Class<*>): IntArray =
    try { AppWidgetManager.getInstance(ctx)?.getAppWidgetIds(ComponentName(ctx, of)) ?: IntArray(0) } catch (_: Exception) { IntArray(0) }

  /** Asks the home screen to add one. False: this home screen can't be asked. */
  fun ask(ctx: Context, kind: Kind): Boolean = try {
    val wm = AppWidgetManager.getInstance(ctx)
    wm != null && wm.isRequestPinAppWidgetSupported &&
      wm.requestPinAppWidget(ComponentName(ctx, kind.of), null, null)
  } catch (_: Exception) {
    false
  }

  /** Draws every widget again, off the main thread. `done` runs afterwards. */
  fun redraw(ctx: Context, done: () -> Unit = {}) {
    // one redraw waiting is enough: it'll show whatever is newest by then
    if (!waiting.compareAndSet(false, true)) {
      worker.execute(done)
      return
    }
    worker.execute {
      waiting.set(false)
      try {
        val s = song ?: load(ctx).also { song = it }
        if (colorsFor !== s.cover || s.cover == null) {
          colorsFor = s.cover
          colors = CoverColors.from(s.cover)
        }
        val wm = AppWidgetManager.getInstance(ctx)
        if (wm != null) {
          shown.clear()
          for (kind in Kind.values()) for (id in ids(ctx, kind.of)) put(ctx, wm, id, s, kind)
        }
      } catch (e: Exception) {
        Log.w("Sono", "couldn't draw the widgets: $e")
      } finally {
        done()
      }
    }
  }

  private fun put(ctx: Context, wm: AppWidgetManager, id: Int, s: WidgetSong, kind: Kind) {
    val cover = kind == Kind.COVER
    val o = wm.getAppWidgetOptions(id)
    val sideways = ctx.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
    val w = o.getInt(if (sideways) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
    val h = o.getInt(if (sideways) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)
    for (again in 1..4) {
      val views = build(ctx, s, colors, loud, kind, if (w > 0) w else if (cover) 160 else 320, if (h > 0) h else if (cover) 160 else 72)
      try {
        wm.updateAppWidget(id, views)
        shown[id] = views.layoutId
        return
      } catch (e: IllegalArgumentException) {
        // too much for this phone: smaller pictures, from now on
        Log.i("Sono", "smaller widget pictures: $e")
        pictureBytes = pictureBytes * 2 / 5
      } catch (e: Exception) {
        Log.w("Sono", "a widget didn't take its picture: $e")
        return
      }
    }
  }

  /** One widget, `w` x `h` dp. */
  fun build(ctx: Context, s: WidgetSong, coverColors: CoverColors, loud: Loudness, kind: Kind, w: Int, h: Int): RemoteViews {
    val cover = kind == Kind.COVER
    val mono = kind == Kind.MONO
    val colors = if (mono) CoverColors.SOFT else coverColors
    val card = !cover && h >= 136
    val layout = when {
      cover -> if (s.playing && !slides) R.layout.widget_cover_moving else R.layout.widget_cover_still
      card -> if (s.playing && !slides) R.layout.widget_card_moving else R.layout.widget_card_still
      else -> if (s.playing && !slides) R.layout.widget_row_moving else R.layout.widget_row_still
    }
    val v = RemoteViews(ctx.packageName, layout)
    if (!s.playing) pose = straight
    if (slides) lean(v, pose)
    val density = ctx.resources.displayMetrics.density

    if (slides) {
      val part = if (cover) 0.55f else if (card) 0.7f else 0.8f // how much of the widget it reaches over (layout-v31)
      val wave = RemoteViews(ctx.packageName, when {
        cover -> if (s.playing) R.layout.widget_strips_cover_moving else R.layout.widget_strips_cover_still
        card -> if (s.playing) R.layout.widget_strips_card_moving else R.layout.widget_strips_card_still
        else -> if (s.playing) R.layout.widget_strips_row_moving else R.layout.widget_strips_row_still
      })
      for (i in strips.indices) {
        wave.setInt(strips[i], "setColorFilter", colors.waves[i])
        wave.setFloat(hills[i], "setPivotY", h * part * density)
        if (!s.playing) wave.setFloat(hills[i], "setScaleY", 0.3f - 0.03f * i)
      }
      // Going in is what starts it sliding. "Stable" with the same number means the launcher
      // keeps the one it has when there's news, so it slides on instead of starting over.
      v.removeAllViews(R.id.widget_wave)
      v.addStableView(R.id.widget_wave, wave, if (s.playing) 1 else 2)
      if (s.playing) hills(v)
    } else flipbook(v, s, colors, loud, card, w, h, density)

    if (cover) {
      val k = min(min(density, 900f / max(w, h)), sqrt(pictureBytes * 0.2f / (w.toFloat() * h * 4)))
      v.setImageViewBitmap(R.id.widget_back, WavePaint.rounded(s.cover, colors, (w * k).toInt(), (h * k).toInt(), CORNER * k, true))
    } else {
      if (mono) v.setImageViewResource(R.id.widget_back, R.drawable.widget_card_mono) else v.setInt(R.id.widget_back, "setColorFilter", colors.back)
      val dp = if (card) 60 else 40
      val k = min(density, sqrt(pictureBytes * 0.2f / 4) / dp)
      val small = WavePaint.rounded(s.cover, colors, (dp * k).toInt(), (dp * k).toInt(), (if (card) 12 else 10) * k, false)
      v.setImageViewBitmap(R.id.widget_cover, if (mono) WavePaint.faded(small) else small)
      // not enough room for a name and three buttons: keep the name
      if (!card) for (b in intArrayOf(R.id.widget_prev, R.id.widget_next)) v.setViewVisibility(b, if (w < 250) View.GONE else View.VISIBLE)
      // (a slider needs some height too, and a song that has a length)
      v.setViewVisibility(R.id.widget_slider, if (h < (if (card) 160 else 64)) View.GONE else View.VISIBLE)
      // as much of the space that's left as it can have, to be easy to hit
      if (slides) v.setViewLayoutHeight(R.id.widget_slider, (h - (if (card) 136 else 44)).coerceIn(20, 36).toFloat(), TypedValue.COMPLEX_UNIT_DIP)
      slider(v)
      for ((i, spot) in spots.withIndex()) v.setOnClickPendingIntent(spot, seek(ctx, i))
    }
    v.setInt(R.id.widget_circle, "setColorFilter", colors.accent)

    v.setTextViewText(R.id.widget_title, s.title ?: ctx.getString(R.string.widget_nothing))
    v.setTextViewText(R.id.widget_artist, if (s.title == null) ctx.getString(R.string.widget_nothing_hint) else s.artist)
    v.setViewVisibility(R.id.widget_artist, if (s.title != null && s.artist.isEmpty()) View.GONE else View.VISIBLE)
    v.setImageViewResource(R.id.widget_toggle_icon, if (s.playing) R.drawable.widget_pause else R.drawable.widget_play)
    v.setContentDescription(R.id.widget_toggle_icon, ctx.getString(if (s.playing) R.string.widget_pause else R.string.widget_play))

    v.setOnClickPendingIntent(if (slides) android.R.id.background else R.id.widget_root, open(ctx, null))
    v.setOnClickPendingIntent(R.id.widget_toggle, button(ctx, NowPlaying.ACTION_TOGGLE, 1))
    if (!cover) v.setOnClickPendingIntent(R.id.widget_next, button(ctx, NowPlaying.ACTION_NEXT, 2))
    if (!cover) v.setOnClickPendingIntent(R.id.widget_prev, button(ctx, NowPlaying.ACTION_PREV, 3))
    return v
  }

  /** Android 8 to 11: one loop of the wave, a picture for each moment of it. */
  private fun flipbook(v: RemoteViews, s: WidgetSong, colors: CoverColors, loud: Loudness, tall: Boolean, w: Int, h: Int, density: Float) {
    val frames = if (s.playing) FRAMES else 1
    val scale = min(density, sqrt(pictureBytes * 0.75f / (w.toFloat() * h * 4 * FRAMES)))
    for (i in 0 until frames) {
      val pic = WavePaint.alone(
        (w * scale).toInt(), (h * scale).toInt(), if (tall) 0.3f else 0.2f, if (tall) 0.9f else 0.62f, CORNER * scale, max(1f, 1.6f * scale),
        if (s.playing) loud else Loudness.CALM, colors, i / FRAMES.toFloat(),
      )
      v.setImageViewBitmap(frameIds[i], pic)
    }
  }

  fun openIntent(ctx: Context, action: String?): Intent {
    val i = Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    if (action != null) return i.setAction(action)
    return i.setAction(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
  }

  private fun open(ctx: Context, action: String?): PendingIntent =
    PendingIntent.getActivity(ctx, if (action == null) 10 else 11, openIntent(ctx, action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

  /** While Sono runs, its buttons work without opening it. When it doesn't, there's nothing to
   *  press them on, so they open Sono, which starts playing. */
  private fun button(ctx: Context, action: String, code: Int): PendingIntent {
    if (NowPlaying.channel == null) return open(ctx, ACTION_PLAY)
    val i = Intent(ctx, WidgetButtons::class.java).setAction(action).addFlags(Intent.FLAG_RECEIVER_FOREGROUND) // (or Android may take its time)
    return PendingIntent.getBroadcast(ctx, code, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
  }

  private fun seek(ctx: Context, spot: Int): PendingIntent {
    if (NowPlaying.channel == null) return open(ctx, ACTION_PLAY)
    // (the first one is the very start, the others the middle of where they are)
    val to = if (spot == 0) 0f else (spot + 0.5f) / spots.size
    val i = Intent(ctx, WidgetButtons::class.java).setAction(NowPlaying.ACTION_SEEK).putExtra("to", to).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
    return PendingIntent.getBroadcast(ctx, 100 + spot, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
  }

  // ------------------------------------------------------------------ the last song, on disk

  private fun prefs(ctx: Context) = ctx.getSharedPreferences("sono-widget", Context.MODE_PRIVATE)
  private fun coverFile(ctx: Context) = File(ctx.filesDir, "widget-cover.jpg")

  private fun save(ctx: Context, s: WidgetSong) {
    if (s.title == null) return // nothing's on: keep showing the last song
    try {
      prefs(ctx).edit().putString("title", s.title).putString("artist", s.artist).apply()
      val f = coverFile(ctx)
      if (s.cover == null) f.delete() else f.outputStream().use { s.cover.compress(Bitmap.CompressFormat.JPEG, 88, it) }
    } catch (e: Exception) {
      Log.w("Sono", "couldn't keep the song for the widgets: $e")
    }
  }

  /** The last song, paused: what a widget shows before Sono has been opened. */
  private fun load(ctx: Context): WidgetSong {
    val p = prefs(ctx)
    val cover = try { BitmapFactory.decodeFile(coverFile(ctx).path) } catch (_: Exception) { null }
    return WidgetSong(p.getString("title", null), p.getString("artist", "") ?: "", cover, false)
  }

  /** Nothing is loaded any more (or Sono was closed): the last song stays, paused. */
  fun rest(ctx: Context) {
    song?.let { song = WidgetSong(it.title, it.artist, it.cover, false) }
    redraw(ctx)
  }
}

open class SonoWidget : AppWidgetProvider() {
  override fun onUpdate(ctx: Context, wm: AppWidgetManager, ids: IntArray) = draw(ctx)
  override fun onAppWidgetOptionsChanged(ctx: Context, wm: AppWidgetManager, id: Int, options: Bundle) = draw(ctx)

  private fun draw(ctx: Context) {
    // Android may stop Sono as soon as this returns: ask it to wait for the picture
    val wait = goAsync()
    Widgets.redraw(ctx.applicationContext) { wait?.finish() }
  }
}

class PlayerWidget : SonoWidget()
class CoverWidget : SonoWidget()
class MonoWidget : SonoWidget()

/** The widgets' buttons, while Sono runs. */
class WidgetButtons : BroadcastReceiver() {
  override fun onReceive(ctx: Context, intent: Intent) {
    val app = ctx.applicationContext
    if (NowPlaying.channel == null) {
      // Sono was closed since the widget was drawn: open it, and draw buttons that do that
      try {
        app.startActivity(Widgets.openIntent(app, Widgets.ACTION_PLAY))
      } catch (e: Exception) {
        Log.w("Sono", "couldn't open Sono from the widget: $e")
      }
      val wait = goAsync()
      Widgets.redraw(app) { wait?.finish() }
      return
    }
    when (intent.action) {
      NowPlaying.ACTION_TOGGLE -> NowPlaying.pressedPlay(app)
      NowPlaying.ACTION_NEXT -> NowPlaying.send("next")
      NowPlaying.ACTION_PREV -> NowPlaying.send("prev")
      NowPlaying.ACTION_SEEK -> NowPlaying.pressedSlider(app, intent.getFloatExtra("to", 0f))
    }
  }
}
