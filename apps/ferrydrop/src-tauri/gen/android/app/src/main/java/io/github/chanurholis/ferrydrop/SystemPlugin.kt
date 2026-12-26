package io.github.chanurholis.ferrydrop

import android.app.Activity
import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Environment
import android.provider.OpenableColumns
import android.provider.Settings
import android.util.Log
import android.webkit.WebView
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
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
import java.io.IOException
import java.util.UUID
import java.util.concurrent.Executors
import org.json.JSONArray

@InvokeArg
class WatchArgs {
    lateinit var channel: Channel
}

@InvokeArg
class CopyArgs {
    lateinit var uris: Array<String>
}

@InvokeArg
class TransferringArgs {
    var active: Boolean = false
    lateinit var title: String
}

private const val NETWORK = "network"
private const val NOTIFICATIONS = "notifications"

/** What the Rust code in `phone.rs` needs from Android. */
@TauriPlugin(
    permissions = [
        Permission(strings = ["android.permission.ACCESS_LOCAL_NETWORK"], alias = NETWORK),
        Permission(strings = ["android.permission.POST_NOTIFICATIONS"], alias = NOTIFICATIONS),
    ]
)
class SystemPlugin(private val activity: Activity) : Plugin(activity) {
    /** Copies of the files that the user wants to send. */
    private val outgoing = File(activity.cacheDir, "outgoing")
    private val worker = Executors.newSingleThreadExecutor()
    private val multicast =
        (activity.applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
            .createMulticastLock("ferrydrop")
            .apply { setReferenceCounted(false) }
    private var shared: Channel? = null

    override fun load(webView: WebView) {
        super.load(webView)
        multicast.acquire()
        worker.execute { outgoing.deleteRecursively() }
    }

    override fun onResume() {
        multicast.acquire()
    }

    override fun onPause() {
        // Hearing every device in the network needs a lot of energy.
        multicast.release()
    }

    override fun onNewIntent(intent: Intent) {
        share(intent)
    }

    /** Asks for the permissions, and tells what the app needs to know about this phone. */
    @Command
    fun prepare(invoke: Invoke) {
        val needed = buildList {
            if (Build.VERSION.SDK_INT >= 37) add(NETWORK)
            if (Build.VERSION.SDK_INT >= 33) add(NOTIFICATIONS)
        }
        if (needed.all(::isGranted)) {
            describe(invoke)
        } else {
            requestPermissionForAliases(needed.toTypedArray(), invoke, "describe")
        }
    }

    @PermissionCallback
    fun describe(invoke: Invoke) {
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val name = Settings.Global.getString(activity.contentResolver, Settings.Global.DEVICE_NAME)
        invoke.resolve(JSObject().apply {
            put("deviceName", name ?: Build.MODEL)
            put("downloadDir", File(downloads, "FerryDrop").path)
            // The app also works without notifications.
            put("mayUseNetwork", Build.VERSION.SDK_INT < 37 || isGranted(NETWORK))
        })
    }

    private fun isGranted(alias: String) = getPermissionState(alias) == app.tauri.PermissionState.GRANTED

    /** Reports everything that other apps share with this one, from now on. */
    @Command
    fun watch(invoke: Invoke) {
        shared = invoke.parseArgs(WatchArgs::class.java).channel
        share(activity.intent)
        invoke.resolve()
    }

    private fun share(intent: Intent) {
        val channel = shared ?: return
        val uris = when (intent.action) {
            Intent.ACTION_SEND ->
                listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
            Intent.ACTION_SEND_MULTIPLE ->
                IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
            else -> return
        }
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()
        // Android gives the same intent again when it restarts the activity.
        intent.action = Intent.ACTION_MAIN

        worker.execute {
            val message = JSObject()
            try {
                message.put("files", JSONArray(uris.map(::copy)))
                if (uris.isEmpty()) message.put("text", text)
            } catch (problem: Exception) {
                Log.w("FerryDrop", "Shared files cannot be used", problem)
                message.put("error", problem.message ?: problem.toString())
            }
            channel.send(message)
        }
    }

    /** Copies files, because other apps only lend them for a short time and without a path. */
    @Command
    fun copyFiles(invoke: Invoke) {
        val uris = invoke.parseArgs(CopyArgs::class.java).uris
        worker.execute {
            try {
                val paths = uris.map { copy(Uri.parse(it)) }
                invoke.resolve(JSObject().apply { put("files", JSONArray(paths)) })
            } catch (problem: Exception) {
                invoke.reject(problem.message ?: problem.toString())
            }
        }
    }

    private fun copy(uri: Uri): String {
        // Another app could name a file that only this app can read, such as its private key.
        if (uri.scheme != "content") throw IOException("The other app did not allow access to the file")

        val folder = File(outgoing, UUID.randomUUID().toString())
        if (!folder.mkdirs()) throw IOException("There is no space for a copy of the file")
        val copy = File(folder, nameOf(uri))
        val input = activity.contentResolver.openInputStream(uri) ?: throw IOException("The file is gone")
        input.use { source -> copy.outputStream().use { source.copyTo(it) } }
        return copy.path
    }

    private fun nameOf(uri: Uri): String {
        val columns = arrayOf(OpenableColumns.DISPLAY_NAME)
        val name = activity.contentResolver.query(uri, columns, null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) cursor.getString(0) else null
        }
        // The other app chooses the name, so it must not lead to another folder.
        val safe = File(name ?: uri.lastPathSegment.orEmpty()).name
        return if (safe.isEmpty() || safe == "." || safe == "..") "file" else safe
    }

    /** Shows the folder with received files. */
    @Command
    fun showDownloads(invoke: Invoke) {
        try {
            activity.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
            invoke.resolve()
        } catch (problem: Exception) {
            invoke.reject(problem.message ?: problem.toString())
        }
    }

    /** Keeps the phone awake while something is transferred. */
    @Command
    fun setTransferring(invoke: Invoke) {
        val args = invoke.parseArgs(TransferringArgs::class.java)
        val intent = Intent(activity, TransferService::class.java).putExtra(TransferService.TITLE, args.title)
        try {
            if (args.active) {
                ContextCompat.startForegroundService(activity, intent)
            } else {
                // The service stops itself. Android ends the app if a service is stopped too early.
                activity.startService(intent.setAction(TransferService.STOP))
            }
            invoke.resolve()
        } catch (problem: IllegalStateException) {
            // The app is in the background, where Android does not allow a new service.
            invoke.reject(problem.message ?: problem.toString())
        }
    }
}
