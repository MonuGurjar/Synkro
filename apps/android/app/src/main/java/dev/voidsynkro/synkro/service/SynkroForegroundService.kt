package dev.voidsynkro.synkro.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.BitmapFactory
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.RingtoneManager
import android.provider.Settings
import android.telecom.TelecomManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.Binder
import android.os.Build
import android.os.Environment
import android.os.IBinder
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.view.KeyEvent
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import dev.voidsynkro.synkro.R
import dev.voidsynkro.synkro.security.AndroidKeyStoreManager
import dev.voidsynkro.synkro.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import uniffi.synkro_ffi.SynkroAuditEvent
import uniffi.synkro_ffi.SynkroClipboardEvent
import uniffi.synkro_ffi.SynkroDiscoveredPeer
import uniffi.synkro_ffi.SynkroEventListener
import uniffi.synkro_ffi.SynkroFileTransfer
import uniffi.synkro_ffi.SynkroNodeController
import uniffi.synkro_ffi.SynkroNodeInfo
import uniffi.synkro_ffi.SynkroNotificationEvent
import uniffi.synkro_ffi.SynkroPairingHandle
import uniffi.synkro_ffi.SynkroTrustedPeer
import uniffi.synkro_ffi.SynkroWorkflow
import uniffi.synkro_ffi.SynkroWorkflowRun
import uniffi.synkro_ffi.generateEd25519Secret
import java.io.File
import java.io.FileOutputStream

data class PendingFileOffer(
    val transferId: String,
    val peerDeviceId: String,
    val fileName: String,
    val totalBytes: ULong,
    val sha256Hex: String,
)

data class PendingPairingRequest(
    val sessionId: String,
    val peerDeviceId: String,
    val peerName: String,
    val shortCode: String,
)

data class DiagnosticEntry(
    val level: String,
    val message: String,
)

class SynkroForegroundService : Service(), SynkroEventListener {

    companion object {
        private const val CHANNEL_ID = "synkro_node_channel"
        private const val PEER_NOTIF_CHANNEL_ID = "synkro_peer_notifications"
        private const val BOOT_NOTIF_CHANNEL_ID = "synkro_system_boot"
        private const val PAIRING_NOTIF_CHANNEL_ID = "synkro_pairing_requests"
        private const val NOTIFICATION_ID = 1001
        private const val PAIRING_NOTIFICATION_ID = 1003
        private const val SYNKRO_ACCENT_COLOR = 0xFF00513B.toInt()
        private const val DEFAULT_PORT: UShort = 51001u
        private const val PREFS_NAME = "synkro_prefs"
        private const val KEY_AUTO_CLIPBOARD = "auto_clipboard_sync"
        private const val KEY_PRIVILEGED_ENABLED = "privileged_actions_enabled"
        private const val KEY_AUTO_ACCEPT_FILES = "auto_accept_files"
        private const val KEY_BOOT_ALERTS = "boot_alerts_enabled"

        const val ACTION_SEND_CLIPBOARD = "dev.voidsynkro.synkro.action.SEND_CLIPBOARD"
        const val ACTION_RING_PEER = "dev.voidsynkro.synkro.action.RING_PEER"
        const val ACTION_TOGGLE_PAUSE = "dev.voidsynkro.synkro.action.TOGGLE_PAUSE"
        const val ACTION_APPROVE_PAIRING = "dev.voidsynkro.synkro.action.APPROVE_PAIRING"
        const val ACTION_REJECT_PAIRING = "dev.voidsynkro.synkro.action.REJECT_PAIRING"
        const val EXTRA_SESSION_ID = "session_id"
        const val EXTRA_SHORT_CODE = "short_code"
    }

    inner class LocalBinder : Binder() {
        fun getService(): SynkroForegroundService = this@SynkroForegroundService
    }

    private val binder = LocalBinder()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private var multicastLock: WifiManager.MulticastLock? = null
    private var nsdDiscovery: AndroidNsdDiscovery? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    @Volatile
    private var controller: SynkroNodeController? = null
    @Volatile
    private var destroyed = false
    @Volatile
    private var suppressClipboardEcho = false

    private val _running = MutableStateFlow(false)
    val running: StateFlow<Boolean> = _running.asStateFlow()

    private val _nodeInfo = MutableStateFlow<SynkroNodeInfo?>(null)
    val nodeInfo: StateFlow<SynkroNodeInfo?> = _nodeInfo.asStateFlow()

    private val _discoveredPeers = MutableStateFlow<List<SynkroDiscoveredPeer>>(emptyList())
    val discoveredPeers: StateFlow<List<SynkroDiscoveredPeer>> = _discoveredPeers.asStateFlow()

    private val _trustedPeers = MutableStateFlow<List<SynkroTrustedPeer>>(emptyList())
    val trustedPeers: StateFlow<List<SynkroTrustedPeer>> = _trustedPeers.asStateFlow()

    private val _auditEvents = MutableStateFlow<List<SynkroAuditEvent>>(emptyList())
    val auditEvents: StateFlow<List<SynkroAuditEvent>> = _auditEvents.asStateFlow()

    private val _fileTransfers = MutableStateFlow<List<SynkroFileTransfer>>(emptyList())
    val fileTransfers: StateFlow<List<SynkroFileTransfer>> = _fileTransfers.asStateFlow()

    private val _pendingFileOffers = MutableStateFlow<List<PendingFileOffer>>(emptyList())
    val pendingFileOffers: StateFlow<List<PendingFileOffer>> = _pendingFileOffers.asStateFlow()

    private val _clipboardEvents = MutableStateFlow<List<SynkroClipboardEvent>>(emptyList())
    val clipboardEvents: StateFlow<List<SynkroClipboardEvent>> = _clipboardEvents.asStateFlow()

    private val _notificationEvents = MutableStateFlow<List<SynkroNotificationEvent>>(emptyList())
    val notificationEvents: StateFlow<List<SynkroNotificationEvent>> = _notificationEvents.asStateFlow()

    private val _workflows = MutableStateFlow<List<SynkroWorkflow>>(emptyList())
    val workflows: StateFlow<List<SynkroWorkflow>> = _workflows.asStateFlow()

    private val _workflowRuns = MutableStateFlow<List<SynkroWorkflowRun>>(emptyList())
    val workflowRuns: StateFlow<List<SynkroWorkflowRun>> = _workflowRuns.asStateFlow()

    private val _autoClipboardSync = MutableStateFlow(true)
    val autoClipboardSync: StateFlow<Boolean> = _autoClipboardSync.asStateFlow()

    private val _autoAcceptFiles = MutableStateFlow(true)
    val autoAcceptFiles: StateFlow<Boolean> = _autoAcceptFiles.asStateFlow()

    private val _bootAlertsEnabled = MutableStateFlow(true)
    val bootAlertsEnabled: StateFlow<Boolean> = _bootAlertsEnabled.asStateFlow()

    private val _paused = MutableStateFlow(false)
    val paused: StateFlow<Boolean> = _paused.asStateFlow()

    private val _privilegedEnabled = MutableStateFlow(false)
    val privilegedEnabled: StateFlow<Boolean> = _privilegedEnabled.asStateFlow()

    @Volatile
    private var torchIsOn = false

    private val _lastActionResult = MutableStateFlow<String?>(null)
    val lastActionResult: StateFlow<String?> = _lastActionResult.asStateFlow()

    private val _peerNotificationCounter = java.util.concurrent.atomic.AtomicInteger(2000)

    private val _pendingIncomingPairing = MutableStateFlow<PendingPairingRequest?>(null)
    val pendingIncomingPairing: StateFlow<PendingPairingRequest?> = _pendingIncomingPairing.asStateFlow()

    private val _outgoingPairing = MutableStateFlow<SynkroPairingHandle?>(null)
    val outgoingPairing: StateFlow<SynkroPairingHandle?> = _outgoingPairing.asStateFlow()

    private val _diagnostics = MutableStateFlow<List<DiagnosticEntry>>(emptyList())
    val diagnostics: StateFlow<List<DiagnosticEntry>> = _diagnostics.asStateFlow()

    private val _toastEvents = MutableSharedFlow<Pair<String, Boolean>>(extraBufferCapacity = 16)
    val toastEvents: SharedFlow<Pair<String, Boolean>> = _toastEvents.asSharedFlow()

    private val clipboardListener = ClipboardManager.OnPrimaryClipChangedListener {
        if (!_autoClipboardSync.value || suppressClipboardEcho) return@OnPrimaryClipChangedListener
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return@OnPrimaryClipChangedListener
        val text = cm.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
        if (text.isNotEmpty()) {
            pushClipboard(text)
        }
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onCreate() {
        super.onCreate()
        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        _autoClipboardSync.value = prefs.getBoolean(KEY_AUTO_CLIPBOARD, true)
        _privilegedEnabled.value = prefs.getBoolean(KEY_PRIVILEGED_ENABLED, false)
        _autoAcceptFiles.value = prefs.getBoolean(KEY_AUTO_ACCEPT_FILES, true)
        _bootAlertsEnabled.value = prefs.getBoolean(KEY_BOOT_ALERTS, true)
        createNotificationChannel()
        startForegroundCompat("Starting SYNKRO mesh node...")
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.addPrimaryClipChangedListener(clipboardListener)
        SynkroNotificationListenerService.onLocalNotification = { appName, title, body ->
            val ctrl = controller
            if (ctrl != null && !_paused.value) {
                scope.launch {
                    runCatching { ctrl.broadcastNotification(appName, title, body) }
                }
            }
        }
        startNode()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_SEND_CLIPBOARD -> {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val text = cm?.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
                if (text.isNotEmpty()) {
                    pushClipboard(text)
                } else {
                    _toastEvents.tryEmit("Clipboard is empty" to false)
                }
            }
            ACTION_RING_PEER -> {
                val target = _trustedPeers.value.firstOrNull { it.online && it.status == "trusted" }
                    ?: _trustedPeers.value.firstOrNull { it.status == "trusted" }
                if (target != null) {
                    sendRemoteAction(target.deviceId, "device.ring", "")
                } else {
                    _toastEvents.tryEmit("No paired device to ring" to false)
                }
            }
            ACTION_TOGGLE_PAUSE -> {
                setPaused(!_paused.value)
            }
            ACTION_APPROVE_PAIRING -> {
                val sid = intent?.getStringExtra(EXTRA_SESSION_ID).orEmpty()
                val code = intent?.getStringExtra(EXTRA_SHORT_CODE).orEmpty()
                if (sid.isNotEmpty() && code.isNotEmpty()) {
                    approvePairing(sid, code)
                }
            }
            ACTION_REJECT_PAIRING -> {
                val sid = intent?.getStringExtra(EXTRA_SESSION_ID).orEmpty()
                if (sid.isNotEmpty()) {
                    rejectPairing(sid)
                }
            }
        }
        return START_STICKY
    }

    fun setPaused(pause: Boolean) {
        _paused.value = pause
        if (pause) {
            nsdDiscovery?.stop()
            updateNotification("Paused • Tap Resume to reconnect")
        } else {
            nsdDiscovery?.start()
            refreshStatusNotification()
        }
    }

    override fun onDestroy() {
        destroyed = true
        SynkroNotificationListenerService.onLocalNotification = null
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.removePrimaryClipChangedListener(clipboardListener)
        nsdDiscovery?.stop()
        nsdDiscovery = null
        networkCallback?.let { cb ->
            val connMgr = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            runCatching { connMgr?.unregisterNetworkCallback(cb) }
        }
        networkCallback = null
        scope.cancel()
        val ctrl = controller
        controller = null
        _running.value = false
        if (ctrl != null) {
            Thread {
                runCatching { ctrl.shutdown() }
                releaseMulticastLock()
            }.start()
        } else {
            releaseMulticastLock()
        }
        super.onDestroy()
    }

    private fun startNode() {
        scope.launch {
            try {
                acquireMulticastLock()
                val keyManager = AndroidKeyStoreManager(applicationContext)
                val secretBytes = keyManager.loadOrCreateIdentitySecret {
                    generateEd25519Secret()
                }
                val dataDir = File(filesDir, "synkro_data").apply { mkdirs() }.absolutePath
                val deviceName = Build.MODEL ?: "Android-Node"

                val ctrl = SynkroNodeController(
                    dataDir = dataDir,
                    displayName = deviceName,
                    identitySecretBytes = secretBytes,
                    listenPort = DEFAULT_PORT,
                    listener = this@SynkroForegroundService
                )
                if (destroyed) {
                    runCatching { ctrl.shutdown() }
                    return@launch
                }
                val listenAddr = ctrl.start()
                if (destroyed) {
                    runCatching { ctrl.shutdown() }
                    return@launch
                }
                controller = ctrl
                _running.value = true
                val publicDl = File(
                    Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
                    "Synkro"
                )
                val dlDir = if ((publicDl.exists() || publicDl.mkdirs()) && publicDl.canWrite()) {
                    publicDl
                } else {
                    File(filesDir, "downloads").apply { mkdirs() }
                }
                runCatching { ctrl.setDownloadDir(dlDir.absolutePath) }

                val info = ctrl.nodeInfo()
                val nsd = AndroidNsdDiscovery(
                    context = applicationContext,
                    localDeviceId = info.deviceId,
                    localDisplayName = deviceName,
                    listenPort = DEFAULT_PORT.toInt(),
                    onPeerResolved = { deviceId, name, platform, proto, addrs ->
                        scope.launch {
                            runCatching {
                                ctrl.registerDiscoveredPeer(deviceId, name, platform, proto, addrs)
                            }
                        }
                    },
                    onPeerLost = { deviceId ->
                        scope.launch {
                            runCatching {
                                ctrl.unregisterDiscoveredPeer(deviceId)
                            }
                        }
                    },
                    onDiagnostic = { level, msg -> appendDiagnostic(level, msg) }
                )
                nsdDiscovery = nsd
                nsd.start()
                registerNetworkMonitor()

                scope.launch {
                    while (!destroyed) {
                        broadcastBatteryAndNetwork()
                        delay(30_000)
                    }
                }

                refreshState()
                updateNotification("Listening on $listenAddr")
                appendDiagnostic("info", "Node started on $listenAddr")
            } catch (t: Throwable) {
                appendDiagnostic("error", "Node start failed: ${t.message}")
                _toastEvents.tryEmit("Failed to start SYNKRO node: ${t.message}" to true)
            }
        }
    }

    fun refreshState() {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                _nodeInfo.value = ctrl.nodeInfo()
                _discoveredPeers.value = ctrl.discoveredPeers()
                _trustedPeers.value = ctrl.trustedPeers()
                _auditEvents.value = ctrl.auditEvents(50u)
                _fileTransfers.value = ctrl.listTransfers(50u)
                _clipboardEvents.value = ctrl.listClipboardEvents(50u)
                _notificationEvents.value = ctrl.listNotifications(50u)
                _workflows.value = ctrl.listWorkflows()
                _workflowRuns.value = ctrl.listWorkflowRuns(50u)
                refreshStatusNotification()
            }.onFailure {
                appendDiagnostic("warn", "Refresh failed: ${it.message}")
            }
        }
    }

    fun pairWithAddr(addr: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                val handle = ctrl.pairWithAddr(addr)
                _outgoingPairing.value = handle
            }.onFailure {
                _toastEvents.tryEmit("Pairing failed: ${it.message}" to true)
            }
        }
    }

    fun pairViaRelay(deviceId: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                val handle = ctrl.pairViaRelay(deviceId.trim())
                _outgoingPairing.value = handle
            }.onFailure {
                _toastEvents.tryEmit("Relay pairing failed: ${it.message}" to true)
            }
        }
    }

    fun clearOutgoingPairing() {
        _outgoingPairing.value = null
    }

    fun approvePairing(sessionId: String, shortCode: String) {
        val ctrl = controller ?: return
        cancelPairingNotification()
        scope.launch {
            runCatching {
                ctrl.approvePairing(sessionId, shortCode)
                _pendingIncomingPairing.value = null
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Approve failed: ${it.message}" to true)
            }
        }
    }

    fun rejectPairing(sessionId: String, reason: String = "rejected by user") {
        val ctrl = controller ?: return
        cancelPairingNotification()
        scope.launch {
            runCatching {
                ctrl.rejectPairing(sessionId, reason)
                _pendingIncomingPairing.value = null
            }.onFailure {
                _toastEvents.tryEmit("Reject failed: ${it.message}" to true)
            }
        }
    }

    fun connectTrusted(deviceId: String, addr: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.connectTrusted(deviceId, addr)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Connect failed: ${it.message}" to true)
            }
        }
    }

    fun pingPeer(deviceId: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.pingPeer(deviceId)
                refreshState()
            }.onFailure {
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Ping failed: ${it.message}" to true)
            }
        }
    }

    fun revokePeer(deviceId: String, reason: String = "deleted via Android UI") {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.revokePeer(deviceId, reason)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Revoke failed: ${it.message}" to true)
            }
        }
    }

    fun setCapability(deviceId: String, capability: String, granted: Boolean) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.setCapability(deviceId, capability, granted)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Capability update failed: ${it.message}" to true)
            }
        }
    }

    fun setAutoAcceptFiles(enabled: Boolean) {
        _autoAcceptFiles.value = enabled
        getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_AUTO_ACCEPT_FILES, enabled).apply()
    }

    fun setBootAlertsEnabled(enabled: Boolean) {
        _bootAlertsEnabled.value = enabled
        getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_BOOT_ALERTS, enabled).apply()
    }

    fun setAutoClipboardSync(enabled: Boolean) {
        _autoClipboardSync.value = enabled
        getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean(KEY_AUTO_CLIPBOARD, enabled)
            .apply()
    }

    fun setPrivilegedActionsEnabled(enabled: Boolean) {
        _privilegedEnabled.value = enabled
        getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean(KEY_PRIVILEGED_ENABLED, enabled)
            .apply()
    }

    fun setDevicePolicy(deviceId: String, clipboardEnabled: Boolean, notificationEnabled: Boolean) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.setDevicePolicy(deviceId, clipboardEnabled, notificationEnabled)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Policy update failed: ${it.message}" to true)
            }
        }
    }

    fun broadcastNotification(appName: String, title: String, body: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.broadcastNotification(appName, title, body)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Notification failed: ${it.message}" to true)
            }
        }
    }

    fun pushClipboard(text: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.pushClipboard(text)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Clipboard push failed: ${it.message}" to true)
            }
        }
    }

    fun sendFileFromUri(deviceId: String, uri: Uri) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                val fileName = resolveUriDisplayName(uri) ?: "shared_file_${System.currentTimeMillis()}"
                val tempDir = File(cacheDir, "outgoing_files").apply { mkdirs() }
                val tempFile = File(tempDir, fileName)
                contentResolver.openInputStream(uri)?.use { input ->
                    FileOutputStream(tempFile).use { output ->
                        input.copyTo(output)
                    }
                } ?: error("Unable to open selected file")
                ctrl.sendFile(deviceId, tempFile.absolutePath)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Send file failed: ${it.message}" to true)
            }
        }
    }

    fun acceptTransfer(transferId: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.acceptTransfer(transferId, null)
                _pendingFileOffers.value = _pendingFileOffers.value.filterNot { it.transferId == transferId }
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Accept transfer failed: ${it.message}" to true)
            }
        }
    }

    fun rejectTransfer(transferId: String, reason: String = "rejected by user") {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.rejectTransfer(transferId, reason)
                _pendingFileOffers.value = _pendingFileOffers.value.filterNot { it.transferId == transferId }
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Reject transfer failed: ${it.message}" to true)
            }
        }
    }

    fun sendRemoteAction(deviceId: String, actionType: String, targetArg: String = "") {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                val res = ctrl.sendRemoteAction(deviceId, actionType, targetArg)
                if (actionType != "input.mouse_move") {
                    _lastActionResult.value = res.message
                    if (!res.ok) {
                        _toastEvents.tryEmit(res.message to true)
                    }
                    refreshState()
                } else if (!res.ok) {
                    _toastEvents.tryEmit(res.message to true)
                }
            }.onFailure {
                if (actionType != "input.mouse_move") {
                    _lastActionResult.value = "Error: ${it.message}"
                    _toastEvents.tryEmit("Action failed: ${it.message}" to true)
                }
            }
        }
    }

    fun saveWorkflow(definitionJson: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.saveWorkflow(definitionJson)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Save workflow failed: ${it.message}" to true)
            }
        }
    }

    fun setWorkflowEnabled(workflowId: String, enabled: Boolean) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.setWorkflowEnabled(workflowId, enabled)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Toggle failed: ${it.message}" to true)
            }
        }
    }

    fun deleteWorkflow(workflowId: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.deleteWorkflow(workflowId)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Delete failed: ${it.message}" to true)
            }
        }
    }

    fun triggerWorkflow(workflowId: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                val run = ctrl.triggerWorkflow(workflowId)
                if (run.status != "completed") {
                    _toastEvents.tryEmit("Flow ${run.status}" to true)
                }
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Trigger failed: ${it.message}" to true)
            }
        }
    }

    fun setPeerRemoteEndpoint(deviceId: String, remoteEndpoint: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.setPeerRemoteEndpoint(deviceId, remoteEndpoint.trim().ifEmpty { null })
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Endpoint failed: ${it.message}" to true)
            }
        }
    }

    fun setRelayAddr(relayAddr: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.setRelayAddr(relayAddr.trim().ifEmpty { null })
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Relay failed: ${it.message}" to true)
            }
        }
    }

    fun connectViaRelay(deviceId: String) {
        val ctrl = controller ?: return
        scope.launch {
            runCatching {
                ctrl.connectViaRelay(deviceId)
                refreshState()
            }.onFailure {
                _toastEvents.tryEmit("Relay connect failed: ${it.message}" to true)
            }
        }
    }

    private fun resolveUriDisplayName(uri: Uri): String? {
        contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (idx >= 0 && cursor.moveToFirst()) {
                return cursor.getString(idx)
            }
        }
        return uri.lastPathSegment?.substringAfterLast('/')
    }

    private fun broadcastBatteryAndNetwork() {
        val ctrl = controller ?: return
        val bm = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val level = bm?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val scale = bm?.getIntExtra(BatteryManager.EXTRA_SCALE, 100) ?: 100
        val pct = if (level >= 0 && scale > 0) (level * 100) / scale else -1
        val status = bm?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val charging = status == BatteryManager.BATTERY_STATUS_CHARGING ||
            status == BatteryManager.BATTERY_STATUS_FULL

        val cm = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
        val caps = cm?.getNetworkCapabilities(cm.activeNetwork)
        val netType = when {
            caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true -> "wifi"
            caps?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true -> "cellular"
            caps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true -> "ethernet"
            else -> "unknown"
        }
        runCatching {
            ctrl.broadcastStatus(pct, charging, netType)
        }
    }

    private fun triggerLocalRing() {
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val vm = getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
                vm?.defaultVibrator?.vibrate(
                    VibrationEffect.createWaveform(longArrayOf(0, 400, 200, 400), -1)
                )
            } else {
                @Suppress("DEPRECATION")
                val v = getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    v?.vibrate(VibrationEffect.createOneShot(800, VibrationEffect.DEFAULT_AMPLITUDE))
                } else {
                    @Suppress("DEPRECATION")
                    v?.vibrate(800)
                }
            }
            val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
            RingtoneManager.getRingtone(applicationContext, uri)?.play()
        }
    }

    // SynkroEventListener callbacks (invoked on Rust Tokio threads)
    override fun onPeerDiscovered(peer: SynkroDiscoveredPeer) {
        appendDiagnostic("info", "Discovered ${peer.displayName} (${peer.shortId})")
        refreshState()
    }

    override fun onPeerLost(deviceId: String) {
        appendDiagnostic("info", "Peer lost: ${deviceId.take(8)}")
        refreshState()
    }

    override fun onPairingRequested(
        sessionId: String,
        peerDeviceId: String,
        peerName: String,
        shortCode: String
    ) {
        _pendingIncomingPairing.value = PendingPairingRequest(
            sessionId = sessionId,
            peerDeviceId = peerDeviceId,
            peerName = peerName,
            shortCode = shortCode
        )
        appendDiagnostic("info", "Incoming pairing from $peerName (code $shortCode)")
        postPairingNotification(sessionId, peerName, shortCode)
    }

    override fun onPairingCompleted(peerDeviceId: String, peerName: String) {
        cancelPairingNotification()
        _outgoingPairing.value = null
        _pendingIncomingPairing.value = null
        _toastEvents.tryEmit("Paired with $peerName" to false)
        appendDiagnostic("info", "Pairing completed with $peerName")
        refreshState()
    }

    override fun onConnectionChanged(peerDeviceId: String, state: String, detail: String?) {
        appendDiagnostic("info", "Peer ${peerDeviceId.take(8)} -> $state")
        if (state == "connected") {
            scope.launch { broadcastBatteryAndNetwork() }
        }
        refreshState()
    }

    override fun onHeartbeat(peerDeviceId: String, rttMs: ULong) {
        appendDiagnostic("debug", "Heartbeat ${peerDeviceId.take(8)}: ${rttMs}ms")
    }

    override fun onPeerRevoked(peerDeviceId: String) {
        appendDiagnostic("warn", "Peer ${peerDeviceId.take(8)} revoked")
        refreshState()
    }

    override fun onDiagnostic(level: String, message: String) {
        appendDiagnostic(level, message)
        if (level == "error") {
            _outgoingPairing.value = null
            _toastEvents.tryEmit(message to true)
        }
    }

    override fun onFileOffer(
        transferId: String,
        peerDeviceId: String,
        fileName: String,
        totalBytes: ULong,
        sha256Hex: String
    ) {
        if (_autoAcceptFiles.value) {
            acceptTransfer(transferId)
            return
        }
        val offer = PendingFileOffer(transferId, peerDeviceId, fileName, totalBytes, sha256Hex)
        _pendingFileOffers.value = listOf(offer) + _pendingFileOffers.value
        _toastEvents.tryEmit("Incoming file: $fileName" to false)
        postPeerNotification("File Transfer", "Incoming file: $fileName", "Tap to accept or reject in SYNKRO")
        refreshState()
    }

    override fun onFileProgress(
        transferId: String,
        peerDeviceId: String,
        fileName: String,
        transferredBytes: ULong,
        totalBytes: ULong,
        status: String
    ) {
        refreshState()
    }

    override fun onFileCompleted(
        transferId: String,
        peerDeviceId: String,
        fileName: String,
        destPath: String?,
        ok: Boolean,
        error: String?
    ) {
        if (ok && destPath != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val src = File(destPath)
            if (src.exists() && destPath.startsWith(filesDir.absolutePath)) {
                runCatching {
                    val values = android.content.ContentValues().apply {
                        put(MediaStore.Downloads.DISPLAY_NAME, fileName)
                        put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Synkro")
                    }
                    contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)?.let { outUri ->
                        contentResolver.openOutputStream(outUri)?.use { out ->
                            src.inputStream().use { inp -> inp.copyTo(out) }
                        }
                    }
                }
            }
        }
        _toastEvents.tryEmit(
            (if (ok) "Saved: $fileName" else "Transfer failed: ${error ?: fileName}") to !ok
        )
        refreshState()
    }

    override fun onClipboardUpdated(originDeviceId: String, updateId: String, text: String) {
        scope.launch(Dispatchers.Main) {
            suppressClipboardEcho = true
            runCatching {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("SYNKRO", text))
            }
            delay(250)
            suppressClipboardEcho = false
        }
        _toastEvents.tryEmit("Clipboard synced from peer" to false)
        refreshState()
    }

    override fun onNotificationReceived(
        peerDeviceId: String,
        appName: String,
        title: String,
        body: String,
        timestampMs: ULong
    ) {
        if (appName == "SYNKRO Boot") {
            if (_bootAlertsEnabled.value) {
                postSystemBootNotification(title, body)
            }
        } else {
            postPeerNotification(appName, title, body)
        }
        refreshState()
    }

    override fun onDeviceStatusUpdated(
        peerDeviceId: String,
        batteryPercent: Int,
        isCharging: Boolean,
        networkType: String
    ) {
        refreshState()
    }

    override fun onRemoteActionRequested(
        requestId: String,
        peerDeviceId: String,
        actionType: String,
        targetArg: String
    ) {
        val arg = targetArg.trim()
        appendDiagnostic("info", "Remote action $actionType ($arg) from ${peerDeviceId.take(8)}")
        when (actionType) {
            "device.ring" -> {
                triggerLocalRing()
                _toastEvents.tryEmit("Ring requested by paired device" to false)
            }
            "device.alert" -> {
                handleDeviceAlert(arg)
            }
            "media.control" -> {
                val handled = if (arg.startsWith("seek:")) {
                    val ms = arg.removePrefix("seek:").toLongOrNull() ?: 0L
                    SynkroNotificationListenerService.controlActiveMedia("seek", ms)
                } else {
                    SynkroNotificationListenerService.controlActiveMedia(arg)
                }
                if (!handled) {
                    val keyCode = when (arg) {
                        "next" -> KeyEvent.KEYCODE_MEDIA_NEXT
                        "previous" -> KeyEvent.KEYCODE_MEDIA_PREVIOUS
                        "stop" -> KeyEvent.KEYCODE_MEDIA_STOP
                        else -> KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE
                    }
                    dispatchMediaKey(keyCode)
                }
                _toastEvents.tryEmit("Media: $arg" to false)
            }
            "media.volume" -> {
                adjustLocalVolume(arg)
            }
            "notifications.control" -> {
                handleNotificationControl(arg)
            }
            "telecom.control" -> {
                handleTelecomControl(arg)
            }
            "system.lock" -> {
                val locked = SynkroAccessibilityService.lockScreenNow()
                if (!locked) {
                    _toastEvents.tryEmit("Enable SYNKRO Accessibility Service to allow remote screen lock" to true)
                }
            }
            "device.settings" -> {
                handleDeviceSettings(arg)
            }
            "system.open_url" -> {
                runCatching {
                    val intent = Intent(Intent.ACTION_VIEW, Uri.parse(arg)).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    startActivity(intent)
                }
            }
            "system.privileged" -> {
                if (_privilegedEnabled.value) {
                    executePrivilegedCommand(arg)
                } else {
                    appendDiagnostic("warn", "Blocked privileged action $arg (opt-in disabled)")
                }
            }
        }
        refreshState()
    }

    override fun onWorkflowRunUpdated(
        runId: String,
        workflowId: String,
        status: String,
        error: String?
    ) {
        refreshState()
    }

    private fun appendDiagnostic(level: String, message: String) {
        val current = _diagnostics.value
        _diagnostics.value = (listOf(DiagnosticEntry(level, message)) + current).take(100)
    }

    private fun registerNetworkMonitor() {
        val connMgr = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
        var lastHadWifi: Boolean? = null
        var lastNetworkId: String? = connMgr.activeNetwork?.toString()
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                val netId = network.toString()
                if (netId == lastNetworkId) {
                    return
                }
                lastNetworkId = netId
                handleNetworkTransition(connMgr, network)
            }

            override fun onLost(network: Network) {
                if (network.toString() == lastNetworkId) {
                    lastNetworkId = null
                }
                scope.launch {
                    runCatching { controller?.onNetworkChanged() }
                    refreshState()
                }
            }

            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                val hasWifi = caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                if (lastHadWifi != null && lastHadWifi != hasWifi) {
                    handleNetworkTransition(connMgr, network)
                }
                lastHadWifi = hasWifi
            }

            private fun handleNetworkTransition(cm: ConnectivityManager, network: Network) {
                val caps = cm.getNetworkCapabilities(network)
                val hasWifi = caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true
                scope.launch {
                    if (hasWifi) {
                        acquireMulticastLock()
                        runCatching {
                            nsdDiscovery?.stop()
                            delay(450)
                            nsdDiscovery?.start()
                        }
                    }
                    runCatching { controller?.onNetworkChanged() }
                    broadcastBatteryAndNetwork()
                    refreshState()
                }
            }
        }
        runCatching {
            connMgr.registerDefaultNetworkCallback(cb)
            networkCallback = cb
        }
    }

    private fun acquireMulticastLock() {
        if (multicastLock?.isHeld == true) return
        val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager ?: return
        multicastLock = wifi.createMulticastLock("synkro-mdns-lock").apply {
            setReferenceCounted(true)
            acquire()
        }
    }

    private fun releaseMulticastLock() {
        runCatching {
            if (multicastLock?.isHeld == true) {
                multicastLock?.release()
            }
        }
        multicastLock = null
    }

    private fun dispatchMediaKey(keyCode: Int) {
        val am = getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        val now = SystemClock.uptimeMillis()
        am.dispatchMediaKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_DOWN, keyCode, 0))
        am.dispatchMediaKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_UP, keyCode, 0))
    }

    private fun adjustLocalVolume(arg: String) {
        val am = getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        when {
            arg == "up" -> am.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_RAISE, AudioManager.FLAG_SHOW_UI)
            arg == "down" -> am.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_LOWER, AudioManager.FLAG_SHOW_UI)
            arg == "mute" -> am.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_TOGGLE_MUTE, AudioManager.FLAG_SHOW_UI)
            arg.startsWith("stream:") -> {
                val parts = arg.removePrefix("stream:").split(":")
                if (parts.size == 2) {
                    val stream = when (parts[0]) {
                        "ring" -> AudioManager.STREAM_RING
                        "notif" -> AudioManager.STREAM_NOTIFICATION
                        "alarm" -> AudioManager.STREAM_ALARM
                        else -> AudioManager.STREAM_MUSIC
                    }
                    val pct = parts[1].toIntOrNull()?.coerceIn(0, 100) ?: return
                    val maxVol = am.getStreamMaxVolume(stream)
                    am.setStreamVolume(stream, (pct * maxVol) / 100, AudioManager.FLAG_SHOW_UI)
                }
            }
            arg.startsWith("ringer:") -> {
                val mode = when (arg.removePrefix("ringer:")) {
                    "silent" -> AudioManager.RINGER_MODE_SILENT
                    "vibrate" -> AudioManager.RINGER_MODE_VIBRATE
                    else -> AudioManager.RINGER_MODE_NORMAL
                }
                runCatching { am.ringerMode = mode }
            }
            else -> {
                val pct = arg.toIntOrNull()?.coerceIn(0, 100) ?: return
                val maxVol = am.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
                am.setStreamVolume(AudioManager.STREAM_MUSIC, (pct * maxVol) / 100, AudioManager.FLAG_SHOW_UI)
            }
        }
    }

    private fun setTorch(on: Boolean) {
        runCatching {
            val cm = getSystemService(Context.CAMERA_SERVICE) as? CameraManager ?: return
            val camId = cm.cameraIdList.firstOrNull { id ->
                cm.getCameraCharacteristics(id).get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true
            } ?: return
            cm.setTorchMode(camId, on)
            torchIsOn = on
        }
    }

    private fun handleDeviceAlert(arg: String) {
        when (arg) {
            "torch:on" -> setTorch(true)
            "torch:off" -> setTorch(false)
            "torch:toggle" -> setTorch(!torchIsOn)
            "flash" -> {
                scope.launch {
                    repeat(4) {
                        setTorch(true)
                        delay(250)
                        setTorch(false)
                        delay(250)
                    }
                }
            }
            "ring_max" -> {
                scope.launch {
                    runCatching {
                        val am = getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                        val prevVol = am?.getStreamVolume(AudioManager.STREAM_ALARM) ?: 0
                        val maxVol = am?.getStreamMaxVolume(AudioManager.STREAM_ALARM) ?: 7
                        am?.setStreamVolume(AudioManager.STREAM_ALARM, maxVol, 0)
                        val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
                            ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
                        val ringtone = RingtoneManager.getRingtone(applicationContext, uri)
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
                            ringtone?.audioAttributes = AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_ALARM)
                                .build()
                        }
                        ringtone?.play()
                        delay(6000)
                        ringtone?.stop()
                        am?.setStreamVolume(AudioManager.STREAM_ALARM, prevVol, 0)
                    }
                }
                _toastEvents.tryEmit("Find My Phone: ringing at max alarm volume" to false)
            }
            else -> triggerLocalRing()
        }
    }

    private fun handleNotificationControl(arg: String) {
        when {
            arg == "dismiss_all" -> SynkroNotificationListenerService.dismissAll()
            arg.startsWith("dismiss:") -> SynkroNotificationListenerService.dismissByKey(arg.removePrefix("dismiss:"))
            arg.startsWith("action:") -> {
                val rest = arg.removePrefix("action:")
                val idx = rest.substringAfterLast(':').toIntOrNull() ?: 0
                val key = rest.substringBeforeLast(':')
                SynkroNotificationListenerService.triggerAction(key, idx)
            }
            arg.startsWith("reply:") -> {
                val rest = arg.removePrefix("reply:")
                val idx = rest.indexOf(':')
                if (idx > 0) {
                    SynkroNotificationListenerService.sendInlineReply(
                        rest.substring(0, idx),
                        rest.substring(idx + 1)
                    )
                }
            }
        }
    }

    private fun handleTelecomControl(arg: String) {
        val tm = getSystemService(Context.TELECOM_SERVICE) as? TelecomManager
        when {
            arg == "silence_ringer" -> runCatching {
                @Suppress("DEPRECATION")
                tm?.silenceRinger()
            }
            arg == "end_call" -> runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    @Suppress("DEPRECATION")
                    tm?.endCall()
                }
            }
            arg.startsWith("dial:") -> runCatching {
                val num = arg.removePrefix("dial:")
                val intent = Intent(Intent.ACTION_DIAL, Uri.parse("tel:$num")).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(intent)
            }
            arg.startsWith("sms:") -> runCatching {
                val rest = arg.removePrefix("sms:")
                val (num, msg) = rest.split(":", limit = 2)
                val intent = Intent(Intent.ACTION_SENDTO, Uri.parse("smsto:$num")).apply {
                    putExtra("sms_body", msg)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(intent)
            }
        }
    }

    private fun handleDeviceSettings(arg: String) {
        when {
            arg.startsWith("torch:") -> handleDeviceAlert(arg)
            arg.startsWith("dnd:") -> {
                val nm = getSystemService(NotificationManager::class.java)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && nm.isNotificationPolicyAccessGranted) {
                    val mode = when (arg.removePrefix("dnd:")) {
                        "on" -> NotificationManager.INTERRUPTION_FILTER_PRIORITY
                        "off" -> NotificationManager.INTERRUPTION_FILTER_ALL
                        else -> if (nm.currentInterruptionFilter == NotificationManager.INTERRUPTION_FILTER_ALL)
                            NotificationManager.INTERRUPTION_FILTER_PRIORITY else NotificationManager.INTERRUPTION_FILTER_ALL
                    }
                    nm.setInterruptionFilter(mode)
                }
            }
            arg.startsWith("brightness:") -> {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && Settings.System.canWrite(this)) {
                    val pct = arg.removePrefix("brightness:").toIntOrNull()?.coerceIn(5, 100) ?: return
                    Settings.System.putInt(contentResolver, Settings.System.SCREEN_BRIGHTNESS, (pct * 255) / 100)
                }
            }
        }
    }

    private fun executePrivilegedCommand(arg: String) {
        scope.launch {
            val cmd = when (arg) {
                "wifi:on" -> "svc wifi enable"
                "wifi:off" -> "svc wifi disable"
                "bluetooth:on" -> "cmd bluetooth_manager enable"
                "bluetooth:off" -> "cmd bluetooth_manager disable"
                "mobile_data:on" -> "svc data enable"
                "mobile_data:off" -> "svc data disable"
                "airplane:on" -> "cmd connectivity airplane-mode enable"
                "airplane:off" -> "cmd connectivity airplane-mode disable"
                "nfc:on" -> "svc nfc enable"
                "nfc:off" -> "svc nfc disable"
                else -> if (arg.startsWith("screen_timeout:")) {
                    val ms = arg.removePrefix("screen_timeout:").toIntOrNull() ?: return@launch
                    "settings put system screen_off_timeout $ms"
                } else return@launch
            }
            runCatching {
                val proc = Runtime.getRuntime().exec(arrayOf("su", "-c", cmd))
                proc.waitFor()
                appendDiagnostic("info", "Privileged cmd '$cmd' exited ${proc.exitValue()}")
            }.onFailure {
                appendDiagnostic("error", "Privileged cmd failed: ${it.message}")
            }
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(NotificationManager::class.java)
            val nodeChannel = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.notification_channel_name),
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = getString(R.string.notification_channel_desc)
                setShowBadge(false)
            }
            nm.createNotificationChannel(nodeChannel)

            val peerChannel = NotificationChannel(
                PEER_NOTIF_CHANNEL_ID,
                "Synced Device Notifications",
                NotificationManager.IMPORTANCE_DEFAULT
            ).apply {
                description = "Mirrored notifications from connected SYNKRO devices"
            }
            nm.createNotificationChannel(peerChannel)

            val bootChannel = NotificationChannel(
                BOOT_NOTIF_CHANNEL_ID,
                "System Boot Alerts",
                NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "High-priority alerts when your Linux system boots and comes online"
            }
            nm.createNotificationChannel(bootChannel)

            val pairingChannel = NotificationChannel(
                PAIRING_NOTIF_CHANNEL_ID,
                "Pairing Requests",
                NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "Incoming device pairing requests with verification code"
            }
            nm.createNotificationChannel(pairingChannel)
        }
    }

    private fun postPairingNotification(sessionId: String, peerName: String, shortCode: String) {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val openPending = PendingIntent.getActivity(
            this, 20, openIntent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val approveIntent = Intent(this, SynkroForegroundService::class.java).apply {
            action = ACTION_APPROVE_PAIRING
            putExtra(EXTRA_SESSION_ID, sessionId)
            putExtra(EXTRA_SHORT_CODE, shortCode)
        }
        val approvePending = PendingIntent.getService(
            this, 21, approveIntent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val rejectIntent = Intent(this, SynkroForegroundService::class.java).apply {
            action = ACTION_REJECT_PAIRING
            putExtra(EXTRA_SESSION_ID, sessionId)
        }
        val rejectPending = PendingIntent.getService(
            this, 22, rejectIntent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val notif = NotificationCompat.Builder(this, PAIRING_NOTIF_CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_synkro_notification)
            .setColor(SYNKRO_ACCENT_COLOR)
            .setContentTitle("Pairing Request from $peerName")
            .setContentText("Verification Code: $shortCode")
            .setStyle(
                NotificationCompat.BigTextStyle()
                    .bigText("$peerName wants to pair with this device.\nVerification Code: $shortCode")
            )
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setAutoCancel(true)
            .setContentIntent(openPending)
            .addAction(0, "Approve", approvePending)
            .addAction(0, "Reject", rejectPending)
            .build()
        val nm = getSystemService(NotificationManager::class.java)
        runCatching { nm.notify(PAIRING_NOTIFICATION_ID, notif) }
    }

    private fun cancelPairingNotification() {
        val nm = getSystemService(NotificationManager::class.java)
        runCatching { nm.cancel(PAIRING_NOTIFICATION_ID) }
    }

    private fun postSystemBootNotification(title: String, body: String) {
        val intent = Intent(this, MainActivity::class.java)
        val openPending = PendingIntent.getActivity(
            this, 12, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val clipPending = serviceActionPendingIntent(ACTION_SEND_CLIPBOARD, 13)
        val notif = NotificationCompat.Builder(this, BOOT_NOTIF_CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_synkro_notification)
            .setColor(SYNKRO_ACCENT_COLOR)
            .setContentTitle(title)
            .setContentText(body.ifEmpty { "System is online and ready." })
            .setStyle(NotificationCompat.BigTextStyle().bigText(body.ifEmpty { "System is online and ready." }))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setAutoCancel(true)
            .setContentIntent(openPending)
            .addAction(0, "Open", openPending)
            .addAction(0, "Send Clipboard", clipPending)
            .build()
        val nm = getSystemService(NotificationManager::class.java)
        runCatching { nm.notify(1002 + title.hashCode(), notif) }
    }

    private fun postPeerNotification(appName: String, title: String, body: String) {
        val intent = Intent(this, MainActivity::class.java)
        val pendingIntent = PendingIntent.getActivity(
            this, 10, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val notif = NotificationCompat.Builder(this, PEER_NOTIF_CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_synkro_notification)
            .setColor(SYNKRO_ACCENT_COLOR)
            .setContentTitle("$appName • $title")
            .setContentText(body.ifEmpty { title })
            .setStyle(NotificationCompat.BigTextStyle().bigText(body.ifEmpty { title }))
            .setAutoCancel(true)
            .setContentIntent(pendingIntent)
            .build()
        val nm = getSystemService(NotificationManager::class.java)
        runCatching { nm.notify(1002 + title.hashCode(), notif) }
    }

    private fun refreshStatusNotification() {
        if (_paused.value) return
        val onlinePeers = _trustedPeers.value.filter { it.online && it.status == "trusted" }
        val text = if (onlinePeers.isNotEmpty()) {
            val names = onlinePeers.joinToString(", ") { it.displayName }
            "${onlinePeers.size} connected: $names"
        } else {
            val nearbyCount = _discoveredPeers.value.size
            if (nearbyCount > 0) "Ready • $nearbyCount nearby device(s)" else "Ready • Searching nearby devices"
        }
        updateNotification(text)
    }

    private fun serviceActionPendingIntent(action: String, reqCode: Int): PendingIntent {
        val intent = Intent(this, SynkroForegroundService::class.java).apply {
            this.action = action
        }
        return PendingIntent.getService(
            this,
            reqCode,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
    }

    private fun buildNotification(text: String): Notification {
        val intent = Intent(this, MainActivity::class.java)
        val pendingIntent = PendingIntent.getActivity(
            this,
            0,
            intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val onlineCount = _trustedPeers.value.count { it.online && it.status == "trusted" }
        val title = when {
            _paused.value -> "SYNKRO Paused"
            onlineCount > 0 -> "SYNKRO • $onlineCount Device Connected"
            else -> "SYNKRO Mesh Active"
        }
        val pauseLabel = if (_paused.value) "Resume" else "Pause"
        val largeIcon = runCatching {
            BitmapFactory.decodeResource(resources, R.mipmap.ic_launcher_round)
        }.getOrNull()
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle(title)
            .setContentText(text)
            .setSubText(nodeInfo.value?.displayName ?: "Android")
            .setSmallIcon(R.drawable.ic_synkro_notification)
            .setLargeIcon(largeIcon)
            .setColor(SYNKRO_ACCENT_COLOR)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(pendingIntent)
            .addAction(0, "Send Clip", serviceActionPendingIntent(ACTION_SEND_CLIPBOARD, 1))
            .addAction(0, "Ring", serviceActionPendingIntent(ACTION_RING_PEER, 2))
            .addAction(0, pauseLabel, serviceActionPendingIntent(ACTION_TOGGLE_PAUSE, 3))
            .build()
    }

    private fun startForegroundCompat(text: String) {
        val notif = buildNotification(text)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ServiceCompat.startForeground(
                this,
                NOTIFICATION_ID,
                notif,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE
            )
        } else {
            startForeground(NOTIFICATION_ID, notif)
        }
    }

    private fun updateNotification(text: String) {
        val nm = getSystemService(NotificationManager::class.java)
        nm.notify(NOTIFICATION_ID, buildNotification(text))
    }
}
