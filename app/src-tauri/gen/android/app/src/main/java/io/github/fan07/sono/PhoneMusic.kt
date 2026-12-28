package io.github.fan07.sono

// Sono Offline (docs/offline-app.md): the music that's already on the phone, played where it is
// and edited where it is.
//  - Android asks once whether the app may see the phone's music
//  - from Android 11 on, changing files another app put there needs the person's OK each time:
//    one question for the whole batch, however many songs are in it
// The normal app has none of these permissions in its manifest and never calls this.

import android.Manifest
import android.app.Activity
import android.content.ContentUris
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlin.concurrent.thread

@InvokeArg
class ChangeArgs {
  var uris: Array<String> = arrayOf()
}

@InvokeArg
class ChangedArgs {
  var paths: Array<String> = arrayOf()
}

@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.READ_MEDIA_AUDIO], alias = "audio"),
    Permission(strings = [Manifest.permission.READ_EXTERNAL_STORAGE], alias = "read"),
    Permission(strings = [Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE], alias = "write"),
  ]
)
class MusicPlugin(private val activity: Activity) : Plugin(activity) {
  /** Which permission this version of Android wants for the phone's music. */
  private val needed = when {
    Build.VERSION.SDK_INT >= 33 -> "audio"
    Build.VERSION.SDK_INT >= 30 -> "read"
    else -> "write" // (before Android 11 this one also covers changing files)
  }

  private fun isAllowed(): Boolean {
    val name = when (needed) {
      "audio" -> Manifest.permission.READ_MEDIA_AUDIO
      "read" -> Manifest.permission.READ_EXTERNAL_STORAGE
      else -> Manifest.permission.WRITE_EXTERNAL_STORAGE
    }
    return activity.checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED
  }

  private fun answer(invoke: Invoke, yes: Boolean) = invoke.resolve(JSObject().apply { put("allowed", yes) })

  /** May Sono see the phone's music? Doesn't ask. */
  @Command
  fun allowed(invoke: Invoke) = answer(invoke, isAllowed())

  /** The same, asking the person if they haven't said yes yet. */
  @Command
  fun allow(invoke: Invoke) {
    if (isAllowed()) answer(invoke, true) else requestPermissionForAlias(needed, invoke, "allowDone")
  }

  @PermissionCallback
  fun allowDone(invoke: Invoke) = answer(invoke, isAllowed())

  /** Every song on the phone (not ringtones, alarms or voice messages). */
  @Command
  fun songs(invoke: Invoke) {
    thread {
      try {
        val all = MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
        @Suppress("DEPRECATION")
        val columns = arrayOf(MediaStore.Audio.Media._ID, MediaStore.Audio.Media.DATA, MediaStore.Audio.Media.DURATION)
        val songs = JSArray()
        activity.contentResolver.query(all, columns, "${MediaStore.Audio.Media.IS_MUSIC} != 0", null, null)?.use { c ->
          while (c.moveToNext()) {
            val path = c.getString(1) ?: continue
            songs.put(JSObject().apply {
              put("uri", ContentUris.withAppendedId(all, c.getLong(0)).toString())
              put("path", path)
              put("ms", c.getLong(2)) // (0: Android doesn't know)
            })
          }
        }
        invoke.resolve(JSObject().apply { put("songs", songs) })
      } catch (e: Exception) {
        invoke.reject(e.message ?: "the phone's music list didn't open")
      }
    }
  }

  /** "Allow Sono to modify these 12 audio files?" */
  @Command
  fun allowChanges(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 30) return answer(invoke, isAllowed())
    try {
      val uris = invoke.parseArgs(ChangeArgs::class.java).uris.map { Uri.parse(it) }
      val ask = MediaStore.createWriteRequest(activity.contentResolver, uris)
      startIntentSenderForResult(invoke, IntentSenderRequest.Builder(ask.intentSender).build(), "allowChangesDone")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Android couldn't ask for your OK")
    }
  }

  @ActivityCallback
  fun allowChangesDone(invoke: Invoke, result: ActivityResult) = answer(invoke, result.resultCode == Activity.RESULT_OK)

  /** Tell the phone's music list to read these again, so other players show the new names too. */
  @Command
  fun changed(invoke: Invoke) {
    val paths = invoke.parseArgs(ChangedArgs::class.java).paths
    if (paths.isNotEmpty()) MediaScannerConnection.scanFile(activity.applicationContext, paths, null, null)
    invoke.resolve()
  }
}
