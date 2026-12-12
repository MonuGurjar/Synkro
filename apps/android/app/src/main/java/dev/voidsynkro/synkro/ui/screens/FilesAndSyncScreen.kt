package dev.voidsynkro.synkro.ui.screens

import android.content.Intent
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.NotificationsActive
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import dev.voidsynkro.synkro.service.PendingFileOffer
import dev.voidsynkro.synkro.ui.theme.synkroTapScale
import uniffi.synkro_ffi.SynkroClipboardEvent
import uniffi.synkro_ffi.SynkroFileTransfer
import uniffi.synkro_ffi.SynkroNotificationEvent
import uniffi.synkro_ffi.SynkroTrustedPeer

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FilesAndSyncScreen(
    trustedPeers: List<SynkroTrustedPeer>,
    transfers: List<SynkroFileTransfer>,
    pendingOffers: List<PendingFileOffer>,
    autoClipboard: Boolean,
    clipboardEvents: List<SynkroClipboardEvent>,
    notificationEvents: List<SynkroNotificationEvent>,
    onSendFileUri: (String, android.net.Uri) -> Unit,
    onAcceptTransfer: (String) -> Unit,
    onRejectTransfer: (String) -> Unit,
    onToggleAutoClipboard: (Boolean) -> Unit,
    onPushClipboard: (String) -> Unit,
    onBroadcastNotification: (String, String, String) -> Unit,
) {
    var subTab by remember { mutableIntStateOf(0) } // 0 = Files, 1 = Clipboard & Notifications
    val trustedOnly = remember(trustedPeers) { trustedPeers.filter { it.status == "trusted" } }
    var selectedPeerId by remember(trustedOnly) {
        mutableStateOf(
            trustedOnly.firstOrNull { it.online }?.deviceId
                ?: trustedOnly.firstOrNull()?.deviceId
                ?: ""
        )
    }

    val filePicker = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.GetContent()
    ) { uri ->
        if (uri != null && selectedPeerId.isNotEmpty()) {
            onSendFileUri(selectedPeerId, uri)
        }
    }

    var clipInput by remember { mutableStateOf("") }
    var notifTitle by remember { mutableStateOf("") }
    var notifBody by remember { mutableStateOf("") }
    val context = LocalContext.current
    val notifAccessGranted = NotificationManagerCompat
        .getEnabledListenerPackages(context)
        .contains(context.packageName)

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item { Spacer(Modifier.height(4.dp)) }

        item {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "Files & Sync",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.Bold,
                )
                SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                    SegmentedButton(
                        selected = subTab == 0,
                        onClick = { subTab = 0 },
                        shape = SegmentedButtonDefaults.itemShape(index = 0, count = 2),
                    ) { Text("File Transfers") }
                    SegmentedButton(
                        selected = subTab == 1,
                        onClick = { subTab = 1 },
                        shape = SegmentedButtonDefaults.itemShape(index = 1, count = 2),
                    ) { Text("Clipboard & Alerts") }
                }
            }
        }

        if (subTab == 0) {
            item {
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = "Send File to Device",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        if (trustedOnly.isEmpty()) {
                            Text(
                                text = "Pair a device first to send files.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        } else {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                trustedOnly.forEach { peer ->
                                    FilterChip(
                                        selected = peer.deviceId == selectedPeerId,
                                        onClick = { selectedPeerId = peer.deviceId },
                                        label = { Text(peer.displayName) },
                                        shape = CircleShape,
                                    )
                                }
                            }
                            Button(
                                onClick = { filePicker.launch("*/*") },
                                enabled = selectedPeerId.isNotEmpty(),
                                shape = CircleShape,
                                modifier = Modifier.synkroTapScale(),
                            ) {
                                Icon(Icons.Rounded.UploadFile, null, Modifier.size(18.dp))
                                Spacer(Modifier.size(8.dp))
                                Text("Choose File to Send")
                            }
                        }
                    }
                }
            }

            if (pendingOffers.isNotEmpty()) {
                item {
                    Text(
                        text = "Incoming Offers (${pendingOffers.size})",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                items(pendingOffers, key = { it.transferId }) { offer ->
                    Card(
                        shape = RoundedCornerShape(24.dp),
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(
                            modifier = Modifier.padding(16.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(offer.fileName, fontWeight = FontWeight.SemiBold)
                            Text(
                                text = "${offer.totalBytes} bytes",
                                style = MaterialTheme.typography.bodySmall,
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(
                                    onClick = { onAcceptTransfer(offer.transferId) },
                                    shape = CircleShape,
                                    modifier = Modifier.synkroTapScale(),
                                ) {
                                    Icon(Icons.Rounded.Check, null, Modifier.size(16.dp))
                                    Spacer(Modifier.size(4.dp))
                                    Text("Accept")
                                }
                                OutlinedButton(
                                    onClick = { onRejectTransfer(offer.transferId) },
                                    shape = CircleShape,
                                    modifier = Modifier.synkroTapScale(),
                                ) {
                                    Icon(Icons.Rounded.Close, null, Modifier.size(16.dp))
                                    Spacer(Modifier.size(4.dp))
                                    Text("Reject")
                                }
                            }
                        }
                    }
                }
            }

            item {
                Text(
                    text = "Transfer History (${transfers.size})",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
            }

            if (transfers.isEmpty()) {
                item {
                    Card(
                        shape = RoundedCornerShape(24.dp),
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = "No file transfers yet.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(16.dp),
                        )
                    }
                }
            } else {
                items(transfers, key = { it.transferId }) { tr ->
                    val progress = if (tr.totalBytes > 0u) {
                        (tr.transferredBytes.toFloat() / tr.totalBytes.toFloat()).coerceIn(0f, 1f)
                    } else 0f
                    Card(
                        shape = RoundedCornerShape(20.dp),
                        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Column(
                            modifier = Modifier.padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(tr.fileName, fontWeight = FontWeight.Medium)
                                Text(
                                    text = "${tr.direction} • ${tr.status}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            }
                            LinearProgressIndicator(
                                progress = { progress },
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            }
        } else {
            // Clipboard & Notifications
            item {
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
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
                            Column(modifier = Modifier.weight(1f)) {
                                Text("Auto Clipboard Sync", fontWeight = FontWeight.SemiBold)
                                Text(
                                    text = "Automatically sync copied text to paired PC",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            Switch(
                                checked = autoClipboard,
                                onCheckedChange = onToggleAutoClipboard,
                            )
                        }
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            OutlinedTextField(
                                value = clipInput,
                                onValueChange = { clipInput = it },
                                placeholder = { Text("Type text to push...") },
                                singleLine = true,
                                shape = RoundedCornerShape(16.dp),
                                modifier = Modifier.weight(1f),
                            )
                            Button(
                                onClick = {
                                    if (clipInput.isNotEmpty()) {
                                        onPushClipboard(clipInput)
                                        clipInput = ""
                                    }
                                },
                                enabled = clipInput.isNotEmpty(),
                                shape = CircleShape,
                                modifier = Modifier.synkroTapScale(enabled = clipInput.isNotEmpty()),
                            ) {
                                Icon(Icons.Rounded.ContentPaste, null, Modifier.size(16.dp))
                                Spacer(Modifier.size(4.dp))
                                Text("Push")
                            }
                        }
                    }
                }
            }

            item {
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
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
                            Column(modifier = Modifier.weight(1f)) {
                                Text("Notification Mirroring", fontWeight = FontWeight.SemiBold)
                                Text(
                                    text = if (notifAccessGranted) "Active — forwarding to paired devices"
                                    else "Permission needed to mirror Android alerts",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            if (!notifAccessGranted) {
                                FilledTonalButton(
                                    onClick = {
                                        context.startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                                    },
                                    shape = CircleShape,
                                    modifier = Modifier.synkroTapScale(),
                                ) { Text("Enable") }
                            }
                        }

                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedTextField(
                                value = notifTitle,
                                onValueChange = { notifTitle = it },
                                placeholder = { Text("Title") },
                                singleLine = true,
                                shape = RoundedCornerShape(16.dp),
                                modifier = Modifier.weight(1f),
                            )
                            OutlinedTextField(
                                value = notifBody,
                                onValueChange = { notifBody = it },
                                placeholder = { Text("Message") },
                                singleLine = true,
                                shape = RoundedCornerShape(16.dp),
                                modifier = Modifier.weight(1f),
                            )
                        }
                        FilledTonalButton(
                            onClick = {
                                val t = notifTitle.trim().ifEmpty { "SYNKRO Alert" }
                                val b = notifBody.trim().ifEmpty { "Test notification from Android" }
                                onBroadcastNotification("SYNKRO", t, b)
                                notifTitle = ""
                                notifBody = ""
                            },
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(),
                        ) {
                            Icon(Icons.Rounded.Send, null, Modifier.size(16.dp))
                            Spacer(Modifier.size(6.dp))
                            Text("Send Notification to PC")
                        }
                    }
                }
            }

            item {
                Text(
                    text = "Recent Clipboard (${clipboardEvents.size})",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            items(clipboardEvents.take(6), key = { it.updateId }) { ev ->
                Card(
                    shape = RoundedCornerShape(18.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = ev.text,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }

            item {
                Text(
                    text = "Recent Notifications (${notificationEvents.size})",
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            items(notificationEvents.take(6), key = { it.id }) { n ->
                Card(
                    shape = RoundedCornerShape(18.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(modifier = Modifier.padding(12.dp)) {
                        Text("[${n.appName}] ${n.title}", fontWeight = FontWeight.Medium)
                        if (n.body.isNotEmpty()) {
                            Text(n.body, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(12.dp)) }
    }
}
