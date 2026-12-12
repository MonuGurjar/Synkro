package dev.voidsynkro.synkro.service

import android.app.Notification
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.session.MediaSessionManager
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification

class SynkroNotificationListenerService : NotificationListenerService() {

    companion object {
        @Volatile
        var onLocalNotification: ((appName: String, title: String, body: String) -> Unit)? = null

        @Volatile
        private var instance: SynkroNotificationListenerService? = null

        fun dismissByKey(key: String): Boolean {
            val svc = instance ?: return false
            svc.cancelNotification(key)
            return true
        }

        fun dismissAll(): Boolean {
            val svc = instance ?: return false
            svc.cancelAllNotifications()
            return true
        }

        fun triggerAction(key: String, actionIdx: Int): Boolean {
            val svc = instance ?: return false
            val sbn = svc.activeNotifications?.firstOrNull { it.key == key } ?: return false
            val action = sbn.notification?.actions?.getOrNull(actionIdx) ?: return false
            return runCatching {
                action.actionIntent.send()
                true
            }.getOrDefault(false)
        }

        fun sendInlineReply(key: String, replyText: String): Boolean {
            val svc = instance ?: return false
            val sbn = svc.activeNotifications?.firstOrNull { it.key == key } ?: return false
            val actions = sbn.notification?.actions ?: return false
            for (action in actions) {
                val remoteInputs = action.remoteInputs ?: continue
                if (remoteInputs.isNotEmpty()) {
                    val intent = Intent()
                    val bundle = Bundle()
                    for (ri in remoteInputs) {
                        bundle.putCharSequence(ri.resultKey, replyText)
                    }
                    RemoteInput.addResultsToIntent(remoteInputs, intent, bundle)
                    return runCatching {
                        action.actionIntent.send(svc, 0, intent)
                        true
                    }.getOrDefault(false)
                }
            }
            return false
        }

        fun controlActiveMedia(cmd: String, seekDeltaMs: Long = 0L): Boolean {
            val svc = instance ?: return false
            val msm = svc.getSystemService(Context.MEDIA_SESSION_SERVICE) as? MediaSessionManager ?: return false
            val comp = ComponentName(svc, SynkroNotificationListenerService::class.java)
            val controllers = runCatching { msm.getActiveSessions(comp) }.getOrNull().orEmpty()
            val ctrl = controllers.firstOrNull() ?: return false
            val tc = ctrl.transportControls
            when (cmd) {
                "play" -> tc.play()
                "pause" -> tc.pause()
                "play_pause" -> {
                    val state = ctrl.playbackState?.state
                    if (state == android.media.session.PlaybackState.STATE_PLAYING) tc.pause() else tc.play()
                }
                "next" -> tc.skipToNext()
                "previous" -> tc.skipToPrevious()
                "stop" -> tc.stop()
                "seek" -> {
                    val cur = ctrl.playbackState?.position ?: 0L
                    tc.seekTo((cur + seekDeltaMs).coerceAtLeast(0L))
                }
                else -> return false
            }
            return true
        }
    }

    override fun onListenerConnected() {
        super.onListenerConnected()
        instance = this
    }

    override fun onListenerDisconnected() {
        instance = null
        super.onListenerDisconnected()
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        val item = sbn ?: return
        if (item.packageName == packageName) return
        val extras = item.notification?.extras ?: return

        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()?.trim().orEmpty()
        val body = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString()?.trim().orEmpty()
        if (title.isEmpty() && body.isEmpty()) return

        val pm = applicationContext.packageManager
        val appName = runCatching {
            val info = pm.getApplicationInfo(item.packageName, 0)
            pm.getApplicationLabel(info).toString()
        }.getOrElse { item.packageName }

        onLocalNotification?.invoke(appName, title.ifEmpty { appName }, body)
    }
}
