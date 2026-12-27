package io.github.fan07.sono

// Sono on the home screen. Two widgets:
//  - Player: cover, song and buttons; one row, or a bigger player when it's made taller
//  - Cover: the cover itself, with a play button
// Both have Sono's wave. A widget can't draw by itself, so Sono hands the launcher the wave's
// three hills as long strips, and the launcher slides them along (res/anim/widget_wave_*.xml).
// While music plays Sono only tells it, every second or so, how tall the hills should be.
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
import android.util.Log
import android.view.View
import android.widget.RemoteViews
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/** What the widgets show. Kept on disk too, so they still show the last song after a restart. */
class WidgetSong(val title: String?, val artist: String, val cover: Bitmap?, val playing: Boolean)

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
  /** How tall the three hills are now, eased after the music so they never jump. */
  private val tall = floatArrayOf(0.8f, 0.8f, 0.8f)
  /** The widgets there are, and the layout each one has now. */
  private val shown = HashMap<Int, Int>()
  private val slides = Build.VERSION.SDK_INT >= 31
  private var colorsFor: Bitmap? = null
  private var colors = CoverColors.PLAIN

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

  /** How loud the music is now, for the next loop of the wave. */
  fun follow(ctx: Context, now: Loudness) {
    loud = now
    if (!slides) {
      redraw(ctx)
      return
    }
    worker.execute {
      if (song?.playing != true) return@execute
      ease(now)
      val wm = AppWidgetManager.getInstance(ctx) ?: return@execute
      try {
        // (only the heights. Android adds them to what the widget already had and hands the
        // launcher all of it again, so the wave has to be a "stable" view: see build)
        for ((id, layout) in shown) {
          val v = RemoteViews(ctx.packageName, layout)
          heights(v, tall)
          wm.partiallyUpdateAppWidget(id, v)
        }
      } catch (e: Exception) {
        Log.w("Sono", "the widgets' wave can't follow: $e")
      }
    }
  }

  /** How often to call [follow]. */
  val followEvery = if (slides) 1_400L else 10_000L

  private fun ease(now: Loudness) {
    for ((i, l) in floatArrayOf(now.low, now.mid, now.high).withIndex()) {
      val want = 0.42f + 0.58f * l.coerceIn(0f, 1f)
      tall[i] += (want - tall[i]).coerceIn(-0.09f, 0.09f)
    }
  }

  private val strips = intArrayOf(R.id.widget_s0, R.id.widget_s1, R.id.widget_s2)
  private val hills = intArrayOf(R.id.widget_l0, R.id.widget_l1, R.id.widget_l2)

  private fun heights(v: RemoteViews, of: FloatArray) {
    for (i in hills.indices) v.setFloat(hills[i], "setScaleY", of[i])
  }

  fun any(ctx: Context): Boolean = ids(ctx, PlayerWidget::class.java).isNotEmpty() || ids(ctx, CoverWidget::class.java).isNotEmpty()

  private fun ids(ctx: Context, of: Class<*>): IntArray =
    try { AppWidgetManager.getInstance(ctx)?.getAppWidgetIds(ComponentName(ctx, of)) ?: IntArray(0) } catch (_: Exception) { IntArray(0) }

  /** Asks the home screen to add one. False: this home screen can't be asked. */
  fun ask(ctx: Context, cover: Boolean): Boolean = try {
    val wm = AppWidgetManager.getInstance(ctx)
    wm != null && wm.isRequestPinAppWidgetSupported &&
      wm.requestPinAppWidget(ComponentName(ctx, if (cover) CoverWidget::class.java else PlayerWidget::class.java), null, null)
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
          for (id in ids(ctx, PlayerWidget::class.java)) put(ctx, wm, id, s, false)
          for (id in ids(ctx, CoverWidget::class.java)) put(ctx, wm, id, s, true)
        }
      } catch (e: Exception) {
        Log.w("Sono", "couldn't draw the widgets: $e")
      } finally {
        done()
      }
    }
  }

  private fun put(ctx: Context, wm: AppWidgetManager, id: Int, s: WidgetSong, cover: Boolean) {
    val o = wm.getAppWidgetOptions(id)
    val sideways = ctx.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
    val w = o.getInt(if (sideways) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)
    val h = o.getInt(if (sideways) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)
    for (again in 1..4) {
      val views = build(ctx, s, colors, loud, cover, if (w > 0) w else if (cover) 160 else 320, if (h > 0) h else if (cover) 160 else 72)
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
  fun build(ctx: Context, s: WidgetSong, colors: CoverColors, loud: Loudness, cover: Boolean, w: Int, h: Int): RemoteViews {
    val tall = !cover && h >= 136
    val layout = when {
      cover -> if (s.playing && !slides) R.layout.widget_cover_moving else R.layout.widget_cover_still
      tall -> if (s.playing && !slides) R.layout.widget_card_moving else R.layout.widget_card_still
      else -> if (s.playing && !slides) R.layout.widget_row_moving else R.layout.widget_row_still
    }
    val v = RemoteViews(ctx.packageName, layout)
    val density = ctx.resources.displayMetrics.density

    if (slides) {
      // as sharp as the screen, unless that's more than Android takes
      val part = if (cover) 0.55f else if (tall) 0.7f else 0.8f // how much of the widget they reach over (layout-v31)
      val scale = min(density, sqrt(pictureBytes * 0.75f / (2 * 3 * 4 * w.toFloat() * h * part)))
      val strength = if (tall) 0.95f else 0.68f
      val wave = RemoteViews(ctx.packageName, if (s.playing) R.layout.widget_strips_moving else R.layout.widget_strips_still)
      val high = max(1, (h * part * scale).toInt())
      for (i in strips.indices) {
        wave.setImageViewBitmap(strips[i], WavePaint.strip(i, (w * scale).toInt(), high, max(1f, 1.5f * scale), strength, colors))
        wave.setFloat(hills[i], "setPivotY", h * part * density)
      }
      heights(wave, if (s.playing) this.tall else floatArrayOf(0.3f, 0.27f, 0.24f))
      // Going in is what starts it sliding. "Stable" with the same number means the launcher
      // keeps the one it has when there's news, so it slides on instead of starting over.
      v.removeAllViews(R.id.widget_wave)
      v.addStableView(R.id.widget_wave, wave, if (s.playing) 1 else 2)
    } else flipbook(v, s, colors, loud, tall, w, h, density)

    if (cover) {
      val k = min(min(density, 900f / max(w, h)), sqrt(pictureBytes * 0.2f / (w.toFloat() * h * 4)))
      v.setImageViewBitmap(R.id.widget_back, WavePaint.rounded(s.cover, colors, (w * k).toInt(), (h * k).toInt(), CORNER * k, true))
    } else {
      v.setInt(R.id.widget_back, "setColorFilter", colors.back)
      val dp = if (tall) 60 else 48
      val k = min(density, sqrt(pictureBytes * 0.2f / 4) / dp)
      v.setImageViewBitmap(R.id.widget_cover, WavePaint.rounded(s.cover, colors, (dp * k).toInt(), (dp * k).toInt(), 12 * k, false))
      // not enough room for a name and two buttons: keep the name
      if (!tall) v.setViewVisibility(R.id.widget_next, if (w < 230) View.GONE else View.VISIBLE)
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
    if (tall) v.setOnClickPendingIntent(R.id.widget_prev, button(ctx, NowPlaying.ACTION_PREV, 3))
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
    val i = Intent(ctx, WidgetButtons::class.java).setAction(action)
    return PendingIntent.getBroadcast(ctx, code, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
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
    }
  }
}
