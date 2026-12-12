package dev.voidsynkro.synkro.ui.screens

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.BatteryChargingFull
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Mouse
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.RingVolume
import androidx.compose.material.icons.rounded.Security
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import dev.voidsynkro.synkro.ui.theme.SynkroColors
import dev.voidsynkro.synkro.ui.theme.synkroTapScale
import java.net.Inet4Address
import java.net.NetworkInterface
import uniffi.synkro_ffi.SynkroDiscoveredPeer
import uniffi.synkro_ffi.SynkroNodeInfo
import uniffi.synkro_ffi.SynkroTrustedPeer

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun OverviewScreen(
    running: Boolean,
    paused: Boolean,
    nodeInfo: SynkroNodeInfo?,
    discoveredPeers: List<SynkroDiscoveredPeer>,
    trustedPeers: List<SynkroTrustedPeer>,
    onTogglePause: () -> Unit,
    onPushClipboard: () -> Unit,
    onRingFirstPeer: () -> Unit,
    onOpenDevices: () -> Unit,
    onOpenFiles: () -> Unit,
    onOpenControls: (String) -> Unit,
    onOpenControlSection: (String) -> Unit,
    onRequestPermissions: () -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    var resumeTick by remember { mutableIntStateOf(0) }
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                resumeTick++
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    val connectedPeers = trustedPeers.filter { it.online && it.status == "trusted" }
    val pairedOffline = trustedPeers.filter { !it.online && it.status == "trusted" }
    val nearbyOnlyCount = discoveredPeers.count { d -> trustedPeers.none { it.deviceId == d.deviceId } }

    val hasPostNotif = remember(resumeTick) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        } else true
    }
    val hasNotifListener = remember(resumeTick) {
        NotificationManagerCompat.getEnabledListenerPackages(context).contains(context.packageName)
    }
    val ignoringBattery = remember(resumeTick) {
        val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
        pm?.isIgnoringBatteryOptimizations(context.packageName) ?: true
    }

    val displayListenAddr = remember(nodeInfo?.listenAddr, resumeTick) {
        val raw = nodeInfo?.listenAddr ?: return@remember null
        if (!raw.startsWith("0.0.0.0:")) return@remember raw
        val port = raw.substringAfter(':', "51001")
        val lanIp = runCatching {
            NetworkInterface.getNetworkInterfaces()?.toList()
                ?.filter { it.isUp && !it.isLoopback }
                ?.flatMap { it.inetAddresses.toList() }
                ?.firstOrNull { it is Inet4Address && !it.isLoopbackAddress && !it.isLinkLocalAddress }
                ?.hostAddress
        }.getOrNull()
        if (lanIp != null) "$lanIp:$port" else raw
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item { Spacer(Modifier.height(2.dp)) }

        // Compact Status Card
        item {
            Card(
                shape = RoundedCornerShape(24.dp),
                colors = CardDefaults.cardColors(
                    containerColor = when {
                        paused -> MaterialTheme.colorScheme.surfaceContainerHigh
                        connectedPeers.isNotEmpty() -> MaterialTheme.colorScheme.primaryContainer
                        else -> MaterialTheme.colorScheme.secondaryContainer
                    }
                ),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                            Text(
                                text = when {
                                    paused -> "Paused"
                                    connectedPeers.isNotEmpty() -> "${connectedPeers.size} Connected"
                                    running -> "Mesh Ready"
                                    else -> "Starting..."
                                },
                                style = MaterialTheme.typography.titleLarge,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = displayListenAddr ?: nodeInfo?.listenAddr
                                    ?: "Initializing node...",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        FilledTonalButton(
                            onClick = onTogglePause,
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(),
                        ) {
                            Icon(
                                imageVector = if (paused) Icons.Rounded.PlayArrow else Icons.Rounded.Pause,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(Modifier.size(6.dp))
                            Text(
                                text = if (paused) "Resume" else "Pause",
                                maxLines = 1,
                            )
                        }
                    }

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        StatBadge(
                            label = "Online",
                            value = connectedPeers.size.toString(),
                            modifier = Modifier.weight(1f),
                        )
                        StatBadge(
                            label = "Paired",
                            value = trustedPeers.count { it.status == "trusted" }.toString(),
                            modifier = Modifier.weight(1f),
                        )
                        StatBadge(
                            label = "Nearby",
                            value = nearbyOnlyCount.toString(),
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }

        // Compact Permission Strip (only shown when action needed)
        if (!hasPostNotif || !hasNotifListener || !ignoringBattery) {
            item {
                Surface(
                    shape = RoundedCornerShape(18.dp),
                    color = MaterialTheme.colorScheme.tertiaryContainer,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(Icons.Rounded.Security, null, Modifier.size(16.dp))
                            Text(
                                text = "Setup Needed",
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            if (!hasPostNotif) {
                                AssistChip(
                                    onClick = onRequestPermissions,
                                    label = { Text("Alerts", maxLines = 1) },
                                    leadingIcon = { Icon(Icons.Rounded.NotificationsActive, null, Modifier.size(16.dp)) },
                                    modifier = Modifier.synkroTapScale(),
                                )
                            }
                            if (!hasNotifListener) {
                                AssistChip(
                                    onClick = {
                                        context.startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                                    },
                                    label = { Text("Mirroring", maxLines = 1) },
                                    leadingIcon = { Icon(Icons.Rounded.NotificationsActive, null, Modifier.size(16.dp)) },
                                    modifier = Modifier.synkroTapScale(),
                                )
                            }
                            if (!ignoringBattery) {
                                AssistChip(
                                    onClick = {
                                        runCatching {
                                            context.startActivity(
                                                Intent(
                                                    Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                                                    Uri.parse("package:${context.packageName}")
                                                )
                                            )
                                        }
                                    },
                                    label = { Text("Battery", maxLines = 1) },
                                    leadingIcon = { Icon(Icons.Rounded.BatteryChargingFull, null, Modifier.size(16.dp)) },
                                    modifier = Modifier.synkroTapScale(),
                                )
                            }
                        }
                    }
                }
            }
        }

        // Quick Actions 2x2 Grid
        item {
            SectionTitle("Quick Actions")
        }

        item {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    HomeTile(
                        icon = Icons.Rounded.ContentPaste,
                        title = "Send Clip",
                        subtitle = "Clipboard",
                        onClick = onPushClipboard,
                        modifier = Modifier.weight(1f),
                    )
                    HomeTile(
                        icon = Icons.Rounded.UploadFile,
                        title = "Send File",
                        subtitle = "Share to peer",
                        onClick = onOpenFiles,
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    HomeTile(
                        icon = Icons.Rounded.RingVolume,
                        title = "Ring PC",
                        subtitle = if (connectedPeers.isNotEmpty()) "Alert device" else "Offline",
                        enabled = connectedPeers.isNotEmpty(),
                        onClick = onRingFirstPeer,
                        modifier = Modifier.weight(1f),
                    )
                    HomeTile(
                        icon = Icons.Rounded.Radar,
                        title = "Devices",
                        subtitle = "${nearbyOnlyCount} nearby",
                        onClick = onOpenDevices,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }

        // Remote Hub 2x2 Grid
        item {
            SectionTitle("Remote Hub")
        }

        item {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    HomeTile(
                        icon = Icons.Rounded.MusicNote,
                        title = "Media",
                        subtitle = "Playback & vol",
                        accent = true,
                        onClick = { onOpenControlSection("Media") },
                        modifier = Modifier.weight(1f),
                    )
                    HomeTile(
                        icon = Icons.Rounded.Mouse,
                        title = "Touchpad",
                        subtitle = "Mouse & keys",
                        accent = true,
                        onClick = { onOpenControlSection("Touchpad") },
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    HomeTile(
                        icon = Icons.Rounded.PowerSettingsNew,
                        title = "System",
                        subtitle = "Power & tools",
                        accent = true,
                        onClick = { onOpenControlSection("System") },
                        modifier = Modifier.weight(1f),
                    )
                    HomeTile(
                        icon = Icons.Rounded.Apps,
                        title = "Apps",
                        subtitle = "Launch & tools",
                        accent = true,
                        onClick = { onOpenControlSection("Apps") },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }

        // Connected Devices Section
        item {
            SectionTitle("Devices")
        }

        if (connectedPeers.isEmpty() && pairedOffline.isEmpty()) {
            item {
                Card(
                    shape = RoundedCornerShape(22.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "No paired devices",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        FilledTonalButton(
                            onClick = onOpenDevices,
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(),
                        ) {
                            Icon(Icons.Rounded.Devices, null, Modifier.size(16.dp))
                            Spacer(Modifier.size(6.dp))
                            Text("Pair", maxLines = 1)
                        }
                    }
                }
            }
        } else {
            items(connectedPeers + pairedOffline, key = { it.deviceId }) { peer ->
                Card(
                    shape = RoundedCornerShape(22.dp),
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                    ),
                    modifier = Modifier
                        .fillMaxWidth()
                        .synkroTapScale(enabled = peer.online)
                        .clip(RoundedCornerShape(22.dp))
                        .clickable(enabled = peer.online) { onOpenControls(peer.deviceId) },
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(14.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(40.dp)
                                    .clip(CircleShape)
                                    .background(MaterialTheme.colorScheme.secondaryContainer),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = if (peer.platform.contains("android", true))
                                        Icons.Rounded.PhoneAndroid else Icons.Rounded.Computer,
                                    contentDescription = null,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                            Column(modifier = Modifier.weight(1f)) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(8.dp)
                                            .clip(CircleShape)
                                            .background(
                                                if (peer.online) SynkroColors.Success
                                                else MaterialTheme.colorScheme.outline
                                            )
                                    )
                                    Text(
                                        text = peer.displayName,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                Text(
                                    text = buildString {
                                        append(peer.platform)
                                        append(" • ")
                                        append(if (peer.online) "Online" else "Offline")
                                        peer.lastRttMs?.let { append(" • ${it}ms") }
                                    },
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        FilledTonalIconButton(
                            onClick = { onOpenControls(peer.deviceId) },
                            enabled = peer.online,
                            modifier = Modifier.synkroTapScale(enabled = peer.online),
                        ) {
                            Icon(Icons.Rounded.Tune, contentDescription = "Controls")
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(10.dp)) }
    }
}

@Composable
private fun SectionTitle(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleSmall,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 4.dp),
    )
}

@Composable
private fun HomeTile(
    icon: ImageVector,
    title: String,
    subtitle: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    accent: Boolean = false,
) {
    val containerColor = when {
        !enabled -> MaterialTheme.colorScheme.surfaceContainerLow
        accent -> MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.65f)
        else -> MaterialTheme.colorScheme.surfaceContainerHigh
    }
    val contentAlpha = if (enabled) 1f else 0.45f

    Card(
        shape = RoundedCornerShape(22.dp),
        colors = CardDefaults.cardColors(containerColor = containerColor),
        modifier = modifier
            .height(86.dp)
            .then(if (enabled) Modifier.synkroTapScale() else Modifier)
            .clip(RoundedCornerShape(22.dp))
            .clickable(enabled = enabled, onClick = onClick),
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.7f)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = title,
                    tint = MaterialTheme.colorScheme.primary.copy(alpha = contentAlpha),
                    modifier = Modifier.size(20.dp),
                )
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = contentAlpha),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = contentAlpha),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun StatBadge(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
) {
    Surface(
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.surface.copy(alpha = 0.55f),
        modifier = modifier,
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = value,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
            Text(
                text = label,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
    }
}
