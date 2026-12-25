package io.github.chanurholis.ferrydrop

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/** Shows a notification while files are transferred, so that Android does not stop the app. */
class TransferService : Service() {
    private lateinit var processor: PowerManager.WakeLock
    private lateinit var wifi: WifiManager.WifiLock

    override fun onCreate() {
        super.onCreate()
        val power = getSystemService(Context.POWER_SERVICE) as PowerManager
        processor = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ferrydrop:transfer")
        val network = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        @Suppress("DEPRECATION") // The new mode only works while the screen is on.
        wifi = network.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "ferrydrop:transfer")
        processor.setReferenceCounted(false)
        wifi.setReferenceCounted(false)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val title = intent?.getStringExtra(TITLE) ?: getString(R.string.app_name)
        // Android wants this first, also if the service is about to stop.
        ServiceCompat.startForeground(
            this,
            NOTIFICATION,
            notification(title),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
        )
        if (intent == null || intent.action == STOP) {
            stopSelf()
        } else {
            processor.acquire(LONGEST_TRANSFER)
            wifi.acquire()
        }
        return START_NOT_STICKY
    }

    /** Android allows six hours a day. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        stopSelf()
    }

    override fun onDestroy() {
        processor.release()
        wifi.release()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun notification(title: String) = run {
        val name = getString(R.string.app_name)
        val channel = NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val open = Intent(this, MainActivity::class.java)
        NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_transfer)
            .setContentTitle(title)
            .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setProgress(0, 0, true)
            .setOngoing(true)
            .build()
    }

    companion object {
        const val STOP = "stop"
        const val TITLE = "title"
        private const val CHANNEL = "transfers"
        private const val NOTIFICATION = 1
        private const val LONGEST_TRANSFER = 6 * 60 * 60 * 1000L
    }
}
