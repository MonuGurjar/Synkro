package dev.voidsynkro.synkro.ui.screens

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.material.icons.rounded.AddLink
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.PhoneAndroid
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.voidsynkro.synkro.ui.theme.SynkroColors
import dev.voidsynkro.synkro.ui.theme.synkroTapScale
import uniffi.synkro_ffi.SynkroDiscoveredPeer
import uniffi.synkro_ffi.SynkroTrustedPeer

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NearbyScreen(
    localDeviceId: String = "",
    discoveredPeers: List<SynkroDiscoveredPeer>,
    trustedPeers: List<SynkroTrustedPeer>,
    onPairAddr: (String) -> Unit,
    onPairViaRelay: (String) -> Unit = {},
    onConnectTrusted: (String, String) -> Unit,
    onOpenDetail: (String) -> Unit,
    onOpenControls: (String) -> Unit,
    onDeletePeer: (String) -> Unit,
    onRefresh: () -> Unit,
) {
    var manualAddr by remember { mutableStateOf("") }
    var relayDeviceId by remember { mutableStateOf("") }
    val clipboardManager = LocalClipboardManager.current

    // Filter out already paired/connected devices from Available Nearby so they never show twice
    val trustedIds = remember(trustedPeers) {
        trustedPeers.filter { it.status == "trusted" }.map { it.deviceId }.toSet()
    }
    val connectedPeers = remember(trustedPeers) {
        trustedPeers.filter { it.status == "trusted" }.sortedByDescending { it.online }
    }
    val availableNearby = remember(discoveredPeers, trustedIds) {
        discoveredPeers.filter { it.deviceId !in trustedIds }
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item { Spacer(Modifier.height(4.dp)) }

        // Header
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column {
                    Text(
                        text = "Devices",
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.Bold,
                    )
                }
                FilledTonalButton(onClick = onRefresh, shape = CircleShape, modifier = Modifier.synkroTapScale()) {
                    Icon(Icons.Rounded.Refresh, null, Modifier.size(18.dp))
                    Spacer(Modifier.size(6.dp))
                    Text("Scan")
                }
            }
        }

        // Section 1: Connected & Paired Devices
        item {
            Text(
                text = "Connected & Paired (${connectedPeers.size})",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
        }

        if (connectedPeers.isEmpty()) {
            item {
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "No paired devices yet.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(18.dp),
                    )
                }
            }
        } else {
            items(connectedPeers, key = { it.deviceId }) { peer ->
                val discoveredMatch = discoveredPeers.firstOrNull { it.deviceId == peer.deviceId }
                val connectAddr = discoveredMatch?.addrs?.firstOrNull { !it.startsWith("[") }
                    ?: discoveredMatch?.addrs?.firstOrNull()
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(
                        containerColor = if (peer.online) MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)
                        else MaterialTheme.colorScheme.surfaceContainerHigh,
                    ),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier.weight(1f),
                            ) {
                                Surface(
                                    shape = CircleShape,
                                    color = MaterialTheme.colorScheme.secondaryContainer,
                                    modifier = Modifier.size(44.dp),
                                ) {
                                    Icon(
                                        imageVector = if (peer.platform.contains("android", true))
                                            Icons.Rounded.PhoneAndroid else Icons.Rounded.Computer,
                                        contentDescription = null,
                                        modifier = Modifier.padding(10.dp),
                                    )
                                }
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = peer.displayName,
                                        style = MaterialTheme.typography.titleMedium,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = buildString {
                                            append(peer.platform)
                                            peer.lastRttMs?.let { append(" • ${it}ms") }
                                        },
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                            Surface(
                                shape = CircleShape,
                                color = if (peer.online) SynkroColors.Success.copy(alpha = 0.2f)
                                else MaterialTheme.colorScheme.surfaceContainerHighest,
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    if (peer.online) {
                                        Icon(
                                            Icons.Rounded.CheckCircle,
                                            contentDescription = null,
                                            tint = SynkroColors.Success,
                                            modifier = Modifier.size(14.dp),
                                        )
                                    }
                                    Text(
                                        text = if (peer.online) "Connected" else "Offline",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = if (peer.online) SynkroColors.Success
                                        else MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (peer.online) {
                                Button(
                                    onClick = { onOpenControls(peer.deviceId) },
                                    shape = CircleShape,
                                    modifier = Modifier.weight(1f).synkroTapScale(),
                                ) {
                                    Icon(Icons.Rounded.Tune, null, Modifier.size(16.dp))
                                    Spacer(Modifier.size(6.dp))
                                    Text("Controls", maxLines = 1)
                                }
                            } else if (connectAddr != null) {
                                Button(
                                    onClick = { onConnectTrusted(peer.deviceId, connectAddr) },
                                    shape = CircleShape,
                                    modifier = Modifier.weight(1f).synkroTapScale(),
                                ) {
                                    Icon(Icons.Rounded.Link, null, Modifier.size(16.dp))
                                    Spacer(Modifier.size(6.dp))
                                    Text("Reconnect", maxLines = 1)
                                }
                            } else {
                                Spacer(Modifier.weight(1f))
                            }
                            FilledTonalIconButton(
                                onClick = { onOpenDetail(peer.deviceId) },
                                modifier = Modifier.synkroTapScale(),
                            ) {
                                Icon(Icons.Rounded.Settings, contentDescription = "Manage")
                            }
                            FilledTonalIconButton(
                                onClick = { onDeletePeer(peer.deviceId) },
                                modifier = Modifier.synkroTapScale(),
                                colors = IconButtonDefaults.filledTonalIconButtonColors(
                                    containerColor = MaterialTheme.colorScheme.errorContainer.copy(alpha = 0.55f),
                                    contentColor = MaterialTheme.colorScheme.error,
                                ),
                            ) {
                                Icon(Icons.Rounded.DeleteOutline, contentDescription = "Delete")
                            }
                        }
                    }
                }
            }
        }

        // Section 2: Available Nearby (excluding already paired/connected devices)
        item {
            Text(
                text = "Available Nearby (${availableNearby.size})",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
        }

        if (availableNearby.isEmpty()) {
            item {
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier.padding(18.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            Icons.Rounded.Radar,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                        )
                        Text(
                            text = "No new devices nearby",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        } else {
            items(availableNearby, key = { it.deviceId }) { peer ->
                val addr = peer.addrs.firstOrNull { !it.startsWith("[") } ?: peer.addrs.firstOrNull()
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = peer.displayName,
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "${peer.platform} • ${addr ?: "resolving..."}",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        Button(
                            onClick = { if (addr != null) onPairAddr(addr) },
                            enabled = addr != null,
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(enabled = addr != null),
                        ) {
                            Text("Pair")
                        }
                    }
                }
            }
        }

        // Manual IP Pair Card (great for emulator / cross-subnet)
        item {
            Card(
                shape = RoundedCornerShape(24.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = "Pair by IP or Hostname",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = manualAddr,
                            onValueChange = { manualAddr = it },
                            placeholder = { Text("192.168.1.10:51001 or host:51001") },
                            singleLine = true,
                            shape = RoundedCornerShape(16.dp),
                            modifier = Modifier.weight(1f),
                        )
                        Button(
                            onClick = {
                                val trimmed = manualAddr.trim()
                                if (trimmed.isNotEmpty()) {
                                    onPairAddr(if (':' in trimmed) trimmed else "$trimmed:51001")
                                }
                            },
                            enabled = manualAddr.isNotBlank(),
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(enabled = manualAddr.isNotBlank()),
                        ) {
                            Icon(Icons.Rounded.AddLink, null, Modifier.size(18.dp))
                            Spacer(Modifier.size(6.dp))
                            Text("Pair")
                        }
                    }
                }
            }
        }

        // Online Relay Pair Card (works across any network)
        item {
            Card(
                shape = RoundedCornerShape(24.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Pair Online via Relay",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                        )
                        if (localDeviceId.isNotEmpty()) {
                            FilledTonalButton(
                                onClick = { clipboardManager.setText(AnnotatedString(localDeviceId)) },
                                shape = CircleShape,
                                modifier = Modifier.synkroTapScale(),
                            ) {
                                Icon(Icons.Rounded.ContentCopy, null, Modifier.size(14.dp))
                                Spacer(Modifier.size(4.dp))
                                Text("Copy My ID", style = MaterialTheme.typography.labelSmall)
                            }
                        }
                    }
                    if (localDeviceId.isNotEmpty()) {
                        Text(
                            text = "My ID: $localDeviceId",
                            style = MaterialTheme.typography.bodySmall,
                            fontFamily = FontFamily.Monospace,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = relayDeviceId,
                            onValueChange = { relayDeviceId = it },
                            placeholder = { Text("64-char hex Device ID") },
                            singleLine = true,
                            shape = RoundedCornerShape(16.dp),
                            modifier = Modifier.weight(1f),
                        )
                        Button(
                            onClick = {
                                val trimmed = relayDeviceId.trim()
                                if (trimmed.length == 64) {
                                    onPairViaRelay(trimmed)
                                }
                            },
                            enabled = relayDeviceId.trim().length == 64,
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(enabled = relayDeviceId.trim().length == 64),
                        ) {
                            Icon(Icons.Rounded.Link, null, Modifier.size(18.dp))
                            Spacer(Modifier.size(6.dp))
                            Text("Pair")
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(12.dp)) }
    }
}
