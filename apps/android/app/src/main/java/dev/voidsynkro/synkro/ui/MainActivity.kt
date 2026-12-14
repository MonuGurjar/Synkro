package dev.voidsynkro.synkro.ui

import android.Manifest
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.FolderCopy
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import dev.voidsynkro.synkro.service.SynkroForegroundService
import dev.voidsynkro.synkro.ui.screens.ControlFlowsScreen
import dev.voidsynkro.synkro.ui.screens.ControlPageScreen
import dev.voidsynkro.synkro.ui.screens.DeviceDetailScreen
import dev.voidsynkro.synkro.ui.screens.DiagnosticsScreen
import dev.voidsynkro.synkro.ui.screens.FilesAndSyncScreen
import dev.voidsynkro.synkro.ui.screens.NearbyScreen
import dev.voidsynkro.synkro.ui.screens.OverviewScreen
import dev.voidsynkro.synkro.ui.theme.SynkroColors
import dev.voidsynkro.synkro.ui.theme.SynkroTheme
import dev.voidsynkro.synkro.ui.theme.synkroTapScale

class MainActivity : ComponentActivity() {

    private var boundService by mutableStateOf<SynkroForegroundService?>(null)
    private var isBound = false
    private var sharedUri by mutableStateOf<Uri?>(null)
    private var sharedText by mutableStateOf<String?>(null)

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, service: IBinder?) {
            val binder = service as? SynkroForegroundService.LocalBinder
            boundService = binder?.getService()
            isBound = true
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            boundService = null
            isBound = false
        }
    }

    private val multiPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { /* permissions handled */ }

    private fun requiredRuntimePermissions(): Array<String> {
        val list = mutableListOf<String>()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            list += Manifest.permission.POST_NOTIFICATIONS
            list += Manifest.permission.NEARBY_WIFI_DEVICES
            list += Manifest.permission.READ_MEDIA_IMAGES
            list += Manifest.permission.READ_MEDIA_VIDEO
            list += Manifest.permission.READ_MEDIA_AUDIO
        } else {
            list += Manifest.permission.ACCESS_FINE_LOCATION
            list += Manifest.permission.READ_EXTERNAL_STORAGE
        }
        return list.toTypedArray()
    }

    fun requestSynkroPermissions() {
        val missing = requiredRuntimePermissions().filter {
            ContextCompat.checkSelfPermission(this, it) != PackageManager.PERMISSION_GRANTED
        }
        if (missing.isNotEmpty()) {
            multiPermLauncher.launch(missing.toTypedArray())
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        requestSynkroPermissions()
        handleIncomingIntent(intent)

        val svcIntent = Intent(this, SynkroForegroundService::class.java)
        ContextCompat.startForegroundService(this, svcIntent)
        bindService(svcIntent, connection, Context.BIND_AUTO_CREATE)

        setContent {
            SynkroTheme {
                SynkroAppShell(
                    service = boundService,
                    sharedUri = sharedUri,
                    sharedText = sharedText,
                    onClearShared = {
                        sharedUri = null
                        sharedText = null
                    },
                    onRequestPermissions = { requestSynkroPermissions() },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val stream = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                val text = intent.getStringExtra(Intent.EXTRA_TEXT)
                if (stream != null) sharedUri = stream
                else if (!text.isNullOrBlank()) sharedText = text
            }
            Intent.ACTION_PROCESS_TEXT -> {
                val text = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
                if (!text.isNullOrBlank()) sharedText = text
            }
        }
    }

    override fun onDestroy() {
        if (isBound) {
            unbindService(connection)
            isBound = false
        }
        super.onDestroy()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SynkroAppShell(
    service: SynkroForegroundService?,
    sharedUri: Uri? = null,
    sharedText: String? = null,
    onClearShared: () -> Unit = {},
    onRequestPermissions: () -> Unit,
) {
    var selectedTab by remember { mutableIntStateOf(0) }
    var selectedDeviceId by remember { mutableStateOf<String?>(null) }
    var controlTargetId by remember { mutableStateOf("") }
    var activeControlPage by remember { mutableStateOf<String?>(null) }
    var showDiagnostics by remember { mutableStateOf(false) }
    val snackbarHostState = remember { SnackbarHostState() }

    if (service == null) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(MaterialTheme.colorScheme.background),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = "Starting SYNKRO node...",
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        return
    }

    val running by service.running.collectAsState()
    val paused by service.paused.collectAsState()
    val privilegedEnabled by service.privilegedEnabled.collectAsState()
    val nodeInfo by service.nodeInfo.collectAsState()
    val discoveredPeers by service.discoveredPeers.collectAsState()
    val trustedPeers by service.trustedPeers.collectAsState()
    val auditEvents by service.auditEvents.collectAsState()
    val fileTransfers by service.fileTransfers.collectAsState()
    val pendingFileOffers by service.pendingFileOffers.collectAsState()
    val clipboardEvents by service.clipboardEvents.collectAsState()
    val notificationEvents by service.notificationEvents.collectAsState()
    val workflows by service.workflows.collectAsState()
    val workflowRuns by service.workflowRuns.collectAsState()
    val autoClipboard by service.autoClipboardSync.collectAsState()
    val autoAcceptFiles by service.autoAcceptFiles.collectAsState()
    val bootAlertsEnabled by service.bootAlertsEnabled.collectAsState()
    val incomingPairing by service.pendingIncomingPairing.collectAsState()
    val outgoingPairing by service.outgoingPairing.collectAsState()
    val diagnostics by service.diagnostics.collectAsState()
    val lastActionResult by service.lastActionResult.collectAsState()

    LaunchedEffect(service) {
        service.toastEvents.collect { (msg, _) ->
            snackbarHostState.showSnackbar(msg)
        }
    }

    BackHandler(
        enabled = showDiagnostics || selectedDeviceId != null || activeControlPage != null || selectedTab != 0
    ) {
        when {
            showDiagnostics -> showDiagnostics = false
            selectedDeviceId != null -> selectedDeviceId = null
            activeControlPage != null -> activeControlPage = null
            selectedTab != 0 -> selectedTab = 0
        }
    }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        snackbarHost = { SnackbarHost(hostState = snackbarHostState) },
        topBar = {
            TopAppBar(
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                ),
                title = {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(10.dp)
                                .clip(CircleShape)
                                .background(
                                    when {
                                        paused -> SynkroColors.Warning
                                        running -> SynkroColors.Success
                                        else -> SynkroColors.Warning
                                    }
                                )
                        )
                        Text(
                            text = "SYNKRO",
                            fontWeight = FontWeight.Bold,
                            style = MaterialTheme.typography.titleLarge,
                        )
                    }
                },
                actions = {
                    IconButton(
                        onClick = { showDiagnostics = !showDiagnostics },
                        modifier = Modifier.synkroTapScale(),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Settings,
                            contentDescription = "Diagnostics & Node Info",
                        )
                    }
                },
            )
        },
        bottomBar = {
            if (selectedDeviceId == null && activeControlPage == null && !showDiagnostics) {
                NavigationBar(
                    containerColor = MaterialTheme.colorScheme.surfaceContainer,
                ) {
                    val items = listOf(
                        "Home" to Icons.Rounded.Home,
                        "Devices" to Icons.Rounded.Devices,
                        "Controls" to Icons.Rounded.Tune,
                        "Files" to Icons.Rounded.FolderCopy,
                    )
                    items.forEachIndexed { idx, (label, icon) ->
                        NavigationBarItem(
                            selected = selectedTab == idx,
                            onClick = { selectedTab = idx },
                            icon = { Icon(icon, contentDescription = label) },
                            label = { Text(label, maxLines = 1, softWrap = false) },
                        )
                    }
                }
            }
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
        ) {
            when {
                showDiagnostics -> {
                    DiagnosticsScreen(
                        nodeInfo = nodeInfo,
                        autoAcceptFiles = autoAcceptFiles,
                        autoClipboard = autoClipboard,
                        bootAlertsEnabled = bootAlertsEnabled,
                        privilegedEnabled = privilegedEnabled,
                        diagnostics = diagnostics,
                        auditEvents = auditEvents,
                        onToggleAutoAcceptFiles = { service.setAutoAcceptFiles(it) },
                        onToggleAutoClipboard = { service.setAutoClipboardSync(it) },
                        onToggleBootAlerts = { service.setBootAlertsEnabled(it) },
                        onTogglePrivileged = { service.setPrivilegedActionsEnabled(it) },
                        onSaveRelayAddr = { service.setRelayAddr(it) },
                        onBack = { showDiagnostics = false },
                    )
                }
                selectedDeviceId != null -> {
                    val peer = trustedPeers.firstOrNull { it.deviceId == selectedDeviceId }
                    DeviceDetailScreen(
                        peer = peer,
                        onBack = { selectedDeviceId = null },
                        onPing = { id -> service.pingPeer(id) },
                        onSetCapability = { id, cap, granted -> service.setCapability(id, cap, granted) },
                        onSetDevicePolicy = { id, clip, notif -> service.setDevicePolicy(id, clip, notif) },
                        onSetRemoteEndpoint = { id, ep -> service.setPeerRemoteEndpoint(id, ep) },
                        onConnectViaRelay = { id -> service.connectViaRelay(id) },
                        onRevoke = { id ->
                            service.revokePeer(id)
                            selectedDeviceId = null
                        },
                    )
                }
                activeControlPage != null -> {
                    ControlPageScreen(
                        section = activeControlPage!!,
                        trustedPeers = trustedPeers,
                        initialSelectedPeerId = controlTargetId,
                        lastActionResult = lastActionResult,
                        onSendRemoteAction = { id, act, arg -> service.sendRemoteAction(id, act, arg) },
                        onBack = { activeControlPage = null },
                    )
                }
                else -> when (selectedTab) {
                    0 -> OverviewScreen(
                        running = running,
                        paused = paused,
                        nodeInfo = nodeInfo,
                        discoveredPeers = discoveredPeers,
                        trustedPeers = trustedPeers,
                        onTogglePause = { service.setPaused(!paused) },
                        onPushClipboard = {
                            val cm = service.getSystemService(Context.CLIPBOARD_SERVICE) as? android.content.ClipboardManager
                            val text = cm?.primaryClip?.getItemAt(0)?.coerceToText(service)?.toString().orEmpty()
                            if (text.isNotEmpty()) service.pushClipboard(text)
                            else service.pushClipboard("Hello from Android SYNKRO")
                        },
                        onRingFirstPeer = {
                            val target = trustedPeers.firstOrNull { it.online && it.status == "trusted" }
                            if (target != null) service.sendRemoteAction(target.deviceId, "device.ring", "")
                        },
                        onOpenDevices = { selectedTab = 1 },
                        onOpenFiles = { selectedTab = 3 },
                        onOpenControls = { id ->
                            controlTargetId = id
                            activeControlPage = "System"
                        },
                        onOpenControlSection = { section ->
                            activeControlPage = section
                        },
                        onRequestPermissions = onRequestPermissions,
                    )
                    1 -> NearbyScreen(
                        localDeviceId = nodeInfo?.deviceId.orEmpty(),
                        discoveredPeers = discoveredPeers,
                        trustedPeers = trustedPeers,
                        onPairAddr = { addr -> service.pairWithAddr(addr) },
                        onPairViaRelay = { id -> service.pairViaRelay(id) },
                        onConnectTrusted = { id, addr -> service.connectTrusted(id, addr) },
                        onOpenDetail = { id -> selectedDeviceId = id },
                        onOpenControls = { id ->
                            controlTargetId = id
                            activeControlPage = "System"
                        },
                        onDeletePeer = { id -> service.revokePeer(id) },
                        onRefresh = { service.refreshState() },
                    )
                    2 -> ControlFlowsScreen(
                        workflows = workflows,
                        workflowRuns = workflowRuns,
                        onOpenControlPage = { section -> activeControlPage = section },
                        onSaveWorkflow = { json -> service.saveWorkflow(json) },
                        onSetWorkflowEnabled = { id, en -> service.setWorkflowEnabled(id, en) },
                        onTriggerWorkflow = { id -> service.triggerWorkflow(id) },
                    )
                    else -> FilesAndSyncScreen(
                        trustedPeers = trustedPeers,
                        transfers = fileTransfers,
                        pendingOffers = pendingFileOffers,
                        autoClipboard = autoClipboard,
                        clipboardEvents = clipboardEvents,
                        notificationEvents = notificationEvents,
                        onSendFileUri = { id, uri -> service.sendFileFromUri(id, uri) },
                        onAcceptTransfer = { id -> service.acceptTransfer(id) },
                        onRejectTransfer = { id -> service.rejectTransfer(id) },
                        onToggleAutoClipboard = { service.setAutoClipboardSync(it) },
                        onPushClipboard = { text -> service.pushClipboard(text) },
                        onBroadcastNotification = { app, title, body -> service.broadcastNotification(app, title, body) },
                    )
                }
            }
        }
    }

    outgoingPairing?.let { handle ->
        AlertDialog(
            onDismissRequest = { service.clearOutgoingPairing() },
            shape = RoundedCornerShape(28.dp),
            title = { Text("Verify Pairing Code") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Confirm this 6-digit code matches the Linux PC:")
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(16.dp))
                            .background(MaterialTheme.colorScheme.primaryContainer)
                            .padding(16.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = handle.shortCode,
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                            fontSize = 28.sp,
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = { service.clearOutgoingPairing() },
                    shape = CircleShape,
                    modifier = Modifier.synkroTapScale(),
                ) {
                    Text("Done")
                }
            },
        )
    }

    incomingPairing?.let { req ->
        AlertDialog(
            onDismissRequest = { service.rejectPairing(req.sessionId) },
            shape = RoundedCornerShape(28.dp),
            title = { Text("Pairing Request") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("${req.peerName} wants to pair with this phone.")
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(16.dp))
                            .background(MaterialTheme.colorScheme.primaryContainer)
                            .padding(16.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = req.shortCode,
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                            fontSize = 28.sp,
                            fontFamily = FontFamily.Monospace,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = { service.approvePairing(req.sessionId, req.shortCode) },
                    shape = CircleShape,
                    modifier = Modifier.synkroTapScale(),
                ) { Text("Approve") }
            },
            dismissButton = {
                OutlinedButton(
                    onClick = { service.rejectPairing(req.sessionId) },
                    shape = CircleShape,
                    modifier = Modifier.synkroTapScale(),
                ) { Text("Reject") }
            },
        )
    }

    if (sharedUri != null || sharedText != null) {
        val onlinePeers = trustedPeers.filter { it.online && it.status == "trusted" }
        val targetPeers = onlinePeers.ifEmpty { trustedPeers.filter { it.status == "trusted" } }
        AlertDialog(
            onDismissRequest = onClearShared,
            shape = RoundedCornerShape(24.dp),
            title = { Text(if (sharedUri != null) "Send File to Device" else "Send Text to Device") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (sharedText != null) {
                        Text(
                            text = sharedText.take(120),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    if (targetPeers.isEmpty()) {
                        Text("No paired devices available.")
                    } else {
                        targetPeers.forEach { peer ->
                            if (sharedUri != null) {
                                Button(
                                    onClick = {
                                        service.sendFileFromUri(peer.deviceId, sharedUri)
                                        onClearShared()
                                    },
                                    shape = RoundedCornerShape(14.dp),
                                    modifier = Modifier.fillMaxWidth().synkroTapScale(),
                                ) { Text("Send File to ${peer.displayName}") }
                            } else if (sharedText != null) {
                                Button(
                                    onClick = {
                                        service.pushClipboard(sharedText)
                                        onClearShared()
                                    },
                                    shape = RoundedCornerShape(14.dp),
                                    modifier = Modifier.fillMaxWidth().synkroTapScale(),
                                ) { Text("Send Clipboard (${peer.displayName})") }
                                if (sharedText.trim().startsWith("http")) {
                                    OutlinedButton(
                                        onClick = {
                                            service.sendRemoteAction(peer.deviceId, "system.open_url", sharedText.trim())
                                            onClearShared()
                                        },
                                        shape = RoundedCornerShape(14.dp),
                                        modifier = Modifier.fillMaxWidth().synkroTapScale(),
                                    ) { Text("Open URL on ${peer.displayName}") }
                                }
                                OutlinedButton(
                                    onClick = {
                                        service.sendRemoteAction(peer.deviceId, "input.key_text", sharedText)
                                        onClearShared()
                                    },
                                    shape = RoundedCornerShape(14.dp),
                                    modifier = Modifier.fillMaxWidth().synkroTapScale(),
                                ) { Text("Type on ${peer.displayName}") }
                            }
                        }
                    }
                }
            },
            confirmButton = {
                OutlinedButton(
                    onClick = onClearShared,
                    shape = CircleShape,
                    modifier = Modifier.synkroTapScale(),
                ) { Text("Close") }
            },
        )
    }
}
