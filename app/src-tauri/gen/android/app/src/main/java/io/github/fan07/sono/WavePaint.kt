package io.github.fan07.sono

// Sono's wave, for the places Android draws instead of Sono: the player in the notification
// shade and on the lock screen, and the home screen widgets. Three soft layers in the cover's
// own colours, like the wave inside Sono (app/src/lib/wave.ts): the back one follows the bass,
// the middle one the voices, the front one the highs.

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** How loud the music is right now, 0 to 1. */
class Loudness(val low: Float, val mid: Float, val high: Float) {
  companion object {
    /** Paused: a calm, low wave. */
    val CALM = Loudness(0.12f, 0.08f, 0.04f)
    /** Playing, before Sono has said how loud it is. */
    val USUAL = Loudness(0.6f, 0.5f, 0.4f)
  }
}

/** The colours taken from a cover: a dark one to sit behind, a light one for the play button,
 *  and up to three clearly different ones for the wave. */
class CoverColors(val back: Int, val accent: Int, val waves: IntArray) {
  companion object {
    /** For a song without a cover. */
    val PLAIN = of(listOf(352f, 268f, 28f), 0.75f)

    /** The black and white widget: only grays, and none of them far from the next. */
    val SOFT = CoverColors(Color.rgb(30, 30, 30), Color.rgb(206, 206, 206), intArrayOf(Color.rgb(112, 112, 112), Color.rgb(146, 146, 146), Color.rgb(182, 182, 182)))

    /** Black and white covers get a white wave, not a made-up colour. */
    private val GREY = CoverColors(Color.rgb(24, 24, 27), Color.rgb(240, 240, 244), IntArray(3) { Color.rgb(236, 236, 242) })

    /** Hue, saturation and lightness. (Android's own version of this is in a support library.) */
    private fun hsl(h: Float, s: Float, l: Float): Int {
      val v = l + s * min(l, 1 - l)
      return Color.HSVToColor(floatArrayOf((h + 360f) % 360f, if (v <= 0f) 0f else 2 * (1 - l / v), v))
    }

    private fun of(hues: List<Float>, s: Float) = CoverColors(
      back = hsl(hues[0], min(s, 0.45f), 0.11f),
      accent = hsl(hues[0], max(s, 0.5f), 0.74f), // light enough for a dark icon on top
      waves = intArrayOf(hsl(hues[1], s, 0.56f), hsl(hues[0], s, 0.62f), hsl(hues[2], s, 0.70f)),
    )

    private const val BINS = 36
    private fun apart(a: Float, b: Float): Float {
      val d = abs(a - b) % 360f
      return min(d, 360f - d)
    }

    fun from(cover: Bitmap?): CoverColors {
      if (cover == null) return PLAIN
      val n = 32
      val px = IntArray(n * n)
      Bitmap.createScaledBitmap(cover, n, n, true).getPixels(px, 0, n, 0, 0, n, n)
      val weight = FloatArray(BINS)
      val sat = FloatArray(BINS)
      val hsv = FloatArray(3)
      for (p in px) {
        Color.colorToHSV(p, hsv)
        val vivid = hsv[1] * hsv[2]
        if (vivid < 0.12f) continue
        val b = (hsv[0] / 360f * BINS).toInt().coerceIn(0, BINS - 1)
        weight[b] += vivid
        sat[b] += vivid * hsv[1]
      }
      val order = weight.indices.sortedByDescending { weight[it] }
      val best = order[0]
      if (weight[best] < 5f) return GREY
      val hues = ArrayList<Float>()
      for (b in order) {
        val h = (b + 0.5f) * 360f / BINS
        if (weight[b] > weight[best] * 0.1f && hues.size < 3 && hues.all { apart(it, h) >= 28f }) hues.add(h)
      }
      // a cover in one colour: that colour and its neighbours
      if (hues.size == 1) hues.add(hues[0] - 30f)
      if (hues.size == 2) hues.add(hues[0] + 30f)
      return of(hues, (sat[best] / weight[best]).coerceIn(0.35f, 0.85f))
    }
  }
}

object WavePaint {
  // Each layer is two sines on top of a bulge. The sines go round a whole number of times per
  // loop, so the last frame of a loop runs into the first one without a jump.
  private class Layer(val k1: Float, val k2: Float, val turns1: Int, val turns2: Int, val shift: Float)
  private val layers = arrayOf(
    Layer(1.1f, 2.3f, 1, -1, 0.0f),
    Layer(1.7f, 2.9f, -1, 2, 0.35f),
    Layer(2.3f, 3.7f, 1, -2, 0.7f),
  )

  /** Draws the wave rising from the bottom of `box`: bass in the middle, highs at the edges.
   *  `at` is where in the loop it is, 0 to 1; `line` is how thick the crests are; less
   *  `strength` makes it fainter, for behind words. */
  fun draw(canvas: Canvas, box: RectF, loud: Loudness, colors: CoverColors, at: Float, line: Float, strength: Float = 1f) {
    for ((i, l) in layers.withIndex()) {
      val top = Path()
      var highest = 0f
      val steps = 160
      for (s in 0..steps) {
        val x = s / steps.toFloat()
        // 1 in the middle, 0 at the edges
        val mid = (0.5 - 0.5 * cos(2 * PI * x)).toFloat()
        // the back layer listens to the bass, the front one reaches for the highs
        val bass = loud.low * mid
        val treble = loud.high * (1 - mid)
        val level = when (i) {
          0 -> 0.85f * bass + 0.25f * loud.mid + 0.1f * treble
          1 -> 0.4f * bass + 0.45f * loud.mid + 0.25f * treble
          else -> 0.2f * bass + 0.3f * loud.mid + 0.55f * treble
        }.coerceIn(0f, 1f)
        val a = 2 * PI * (l.k1 * x + l.turns1 * at + l.shift)
        val b = 2 * PI * (l.k2 * x + l.turns2 * at + l.shift * 2)
        val ripple = (0.6 * sin(a) + 0.4 * sin(b)).toFloat()
        val up = box.height() * (0.08f + 0.05f * (2 - i) + level * (0.55f + 0.24f * ripple) + 0.025f * ripple).coerceIn(0.01f, 0.97f)
        highest = max(highest, up)
        val px = box.left + x * box.width()
        if (s == 0) top.moveTo(px, box.bottom - up) else top.lineTo(px, box.bottom - up)
      }
      hill(canvas, box, top, highest, colors.waves[i], line, strength)
    }
  }

  /** One hill: a body that fades out downwards, and a bright crest with a soft glow around it. */
  private fun hill(canvas: Canvas, box: RectF, top: Path, highest: Float, c: Int, line: Float, strength: Float) {
    val p = Paint(Paint.ANTI_ALIAS_FLAG or Paint.DITHER_FLAG)
    val body = Path(top)
    body.lineTo(box.right, box.bottom)
    body.lineTo(box.left, box.bottom)
    body.close()
    p.shader = LinearGradient(
      0f, box.bottom - highest, 0f, box.bottom,
      intArrayOf(withAlpha(c, (175 * strength).toInt()), withAlpha(c, (70 * strength).toInt()), withAlpha(c, 0)),
      floatArrayOf(0f, 0.55f, 1f), Shader.TileMode.CLAMP,
    )
    canvas.drawPath(body, p)
    p.shader = null
    p.style = Paint.Style.STROKE
    p.strokeJoin = Paint.Join.ROUND
    for ((wide, alpha) in listOf(7f to 16, 4.4f to 26, 2.4f to 44)) {
      p.strokeWidth = line * wide
      p.color = withAlpha(c, (alpha * strength).toInt())
      canvas.drawPath(top, p)
    }
    p.strokeWidth = line
    p.color = withAlpha(lighter(c), (245 * strength).toInt())
    canvas.drawPath(top, p)
  }

  /** One of the three hills as a strip that can slide along forever: `w` is one round of it, and
   *  the strip is two of them. It's drawn as tall as loud music makes it. */
  fun strip(layer: Int, w: Int, h: Int, line: Float, strength: Float, colors: CoverColors): Bitmap {
    val out = Bitmap.createBitmap(max(w, 1) * 2, max(h, 1), Bitmap.Config.ARGB_8888)
    val box = RectF(0f, 0f, out.width.toFloat(), h.toFloat())
    // (whole numbers of swells per round, so the end meets the beginning)
    val slow = intArrayOf(1, 1, 2)[layer]
    val fast = intArrayOf(2, 3, 3)[layer]
    val shift = floatArrayOf(0.05f, 0.4f, 0.75f)[layer]
    val middle = floatArrayOf(0.56f, 0.44f, 0.32f)[layer]
    val swing = floatArrayOf(0.27f, 0.23f, 0.18f)[layer]
    val top = Path()
    var highest = 0f
    val steps = 320
    // a little past both ends, so the crest isn't cut off at the edge of the picture
    for (s in -4..steps + 4) {
      val x = 2f * s / steps
      val up = h * (middle + swing * (0.62 * sin(2 * PI * (slow * x + shift)) + 0.38 * sin(2 * PI * (fast * x + shift * 1.7f)))).toFloat()
      highest = max(highest, up)
      if (s == -4) top.moveTo(x * w, h - up) else top.lineTo(x * w, h - up)
    }
    hill(Canvas(out), box, top, highest, colors.waves[layer], line, strength)
    return out
  }

  private fun lighter(c: Int) = Color.rgb(
    Color.red(c) + (255 - Color.red(c)) * 2 / 5, Color.green(c) + (255 - Color.green(c)) * 2 / 5, Color.blue(c) + (255 - Color.blue(c)) * 2 / 5,
  )

  /** The cover, darker towards the bottom, for the wave to go on. */
  fun background(cover: Bitmap?, colors: CoverColors, size: Int): Bitmap {
    val out = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val c = Canvas(out)
    val full = RectF(0f, 0f, size.toFloat(), size.toFloat())
    c.drawColor(colors.back)
    if (cover != null) c.drawBitmap(cover, fill(cover, full), Paint(Paint.FILTER_BITMAP_FLAG))
    shade(c, full, colors.back, 0.45f)
    return out
  }

  /** The cover with the wave over its lower part, for Android's own player. `lean` tilts it all
   *  (in degrees) and `nod` moves it up or down (as a part of its height); it's made just big
   *  enough for that not to show any edges. */
  fun onCover(background: Bitmap, colors: CoverColors, loud: Loudness, at: Float, lean: Float = 0f, nod: Float = 0f): Bitmap {
    val size = background.width
    val out = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val c = Canvas(out)
    val bigger = 1f + 1.1f * abs(lean) * (PI / 180).toFloat() + 2.2f * abs(nod)
    c.translate(size / 2f, size / 2f + nod * size)
    c.rotate(lean)
    c.scale(bigger, bigger)
    c.translate(-size / 2f, -size / 2f)
    c.drawBitmap(background, 0f, 0f, Paint(Paint.FILTER_BITMAP_FLAG))
    val full = RectF(0f, 0f, size.toFloat(), size.toFloat())
    // Many phones show only the middle strip of the picture, as wide as the player: tall
    // enough that the wave is in that strip too.
    draw(c, RectF(0f, size * 0.08f, full.right, size * 0.92f), loud, colors, at, size / 190f)
    return out
  }

  /** Just the wave, on nothing, reaching up to `top` (0 is the very top), with the corners of the widget it sits in cut off. */
  fun alone(w: Int, h: Int, top: Float, strength: Float, corner: Float, line: Float, loud: Loudness, colors: CoverColors, at: Float): Bitmap {
    val out = Bitmap.createBitmap(max(w, 1), max(h, 1), Bitmap.Config.ARGB_8888)
    val c = Canvas(out)
    clipBottomCorners(c, w.toFloat(), h.toFloat(), corner)
    draw(c, RectF(0f, h * top, w.toFloat(), h.toFloat()), loud, colors, at, line, strength)
    return out
  }

  /** A cover cut to `w` x `h` with round corners. `dim` darkens its lower part for text on top. */
  fun rounded(cover: Bitmap?, colors: CoverColors, w: Int, h: Int, corner: Float, dim: Boolean): Bitmap {
    val out = Bitmap.createBitmap(max(w, 1), max(h, 1), Bitmap.Config.ARGB_8888)
    val c = Canvas(out)
    val box = RectF(0f, 0f, w.toFloat(), h.toFloat())
    val p = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    p.shader = if (cover != null) {
      android.graphics.BitmapShader(cover, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).also { it.setLocalMatrix(fill(cover, box)) }
    } else {
      LinearGradient(0f, 0f, box.right, box.bottom, colors.waves[1], colors.waves[0], Shader.TileMode.CLAMP)
    }
    c.drawRoundRect(box, corner, corner, p)
    if (dim) {
      p.shader = LinearGradient(0f, h * 0.25f, 0f, box.bottom, withAlpha(colors.back, 0), withAlpha(colors.back, 235), Shader.TileMode.CLAMP)
      c.drawRoundRect(box, corner, corner, p)
    }
    return out
  }

  /** A picture in black and white, with the darks lifted and the lights turned down. */
  fun faded(b: Bitmap): Bitmap {
    val out = Bitmap.createBitmap(b.width, b.height, Bitmap.Config.ARGB_8888)
    val m = ColorMatrix()
    m.setSaturation(0f)
    m.postConcat(ColorMatrix(floatArrayOf(0.68f, 0f, 0f, 0f, 34f, 0f, 0.68f, 0f, 0f, 34f, 0f, 0f, 0.68f, 0f, 34f, 0f, 0f, 0f, 1f, 0f)))
    val p = Paint()
    p.colorFilter = ColorMatrixColorFilter(m)
    Canvas(out).drawBitmap(b, 0f, 0f, p)
    return out
  }

  private fun shade(c: Canvas, box: RectF, color: Int, from: Float) {
    val p = Paint()
    p.shader = LinearGradient(0f, box.height() * from, 0f, box.bottom, withAlpha(color, 0), withAlpha(color, 190), Shader.TileMode.CLAMP)
    c.drawRect(box, p)
  }

  private fun clipBottomCorners(c: Canvas, w: Float, h: Float, corner: Float) {
    val r = min(corner, min(w / 2, h))
    val path = Path()
    path.addRoundRect(RectF(0f, 0f, w, h), floatArrayOf(0f, 0f, 0f, 0f, r, r, r, r), Path.Direction.CW)
    c.clipPath(path)
  }

  /** Scales a picture to cover `box`, keeping its shape. */
  private fun fill(b: Bitmap, box: RectF): Matrix {
    val k = max(box.width() / b.width, box.height() / b.height)
    val m = Matrix()
    m.setScale(k, k)
    m.postTranslate((box.width() - b.width * k) / 2, (box.height() - b.height * k) / 2)
    return m
  }

  private fun withAlpha(color: Int, alpha: Int) =
    Color.argb(alpha.coerceIn(0, 255), Color.red(color), Color.green(color), Color.blue(color))
}
