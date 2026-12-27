package io.github.fan07.sono

import android.os.Build
import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Phones with back/home/recents buttons put a grey veil behind them unless told not to,
    // which would cut Sono's page off at the bottom.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) window.isNavigationBarContrastEnforced = false
    // Newer Androids draw apps under the status bar, the navigation bar and the keyboard.
    // Keep Sono's page between them so nothing hides behind a bar.
    val root = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime()
      )
      v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
    for (wait in longArrayOf(6_000, 15_000, 30_000, 60_000)) root.postDelayed({ letGo() }, wait)
  }

  override fun onStop() {
    super.onStop()
    letGo()
  }

  // As it starts, Android's web view looks up fonts in Google Play services and leaves those
  // files open until the next memory clean-up. Until then, Play services restarting (it does,
  // to update itself) makes Android stop Sono too, in the middle of a song. So clean up soon,
  // and again later: on a slow phone one of those files can still be busy the first times.
  private fun letGo() {
    Thread { Runtime.getRuntime().gc() }.start()
  }
}
