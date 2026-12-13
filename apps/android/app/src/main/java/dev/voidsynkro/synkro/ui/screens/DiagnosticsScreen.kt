package dev.voidsynkro.synkro.ui.screens

import android.content.Intent
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.voidsynkro.synkro.service.DiagnosticEntry
import dev.voidsynkro.synkro.service.SynkroAccessibilityService
import dev.voidsynkro.synkro.ui.theme.synkroTapScale
import uniffi.synkro_ffi.SynkroAuditEvent
import uniffi.synkro_ffi.SynkroNodeInfo

@Composable
fun DiagnosticsScreen(
    nodeInfo: SynkroNodeInfo?,
    autoAcceptFiles: Boolean,
    autoClipboard: Boolean,
    bootAlertsEnabled: Boolean,
    privilegedEnabled: Boolean,
    diagnostics: List<DiagnosticEntry>,
    auditEvents: List<SynkroAuditEvent>,
    onToggleAutoAcceptFiles: (Boolean) -> Unit,
    onToggleAutoClipboard: (Boolean) -> Unit,
    onToggleBootAlerts: (Boolean) -> Unit,
    onTogglePrivileged: (Boolean) -> Unit,
    onSaveRelayAddr: (String) -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val accessibilityOn = SynkroAccessibilityService.isEnabled()
    var showLogsDialog by remember { mutableStateOf(false) }
    var relayInput by remember(nodeInfo?.relayAddr) {
        mutableStateOf(nodeInfo?.relayAddr.orEmpty())
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                IconButton(onClick = onBack, modifier = Modifier.synkroTapScale()) {
                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Back")
                }
                Text(
                    text = "Settings & Node Info",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                )
            }
        }

        item {
            Card(
                shape = RoundedCornerShape(22.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("Preferences", fontWeight = FontWeight.SemiBold)
                    SettingSwitchRow(
                        title = "Auto-Accept Files",
                        subtitle = "Save incoming files directly to Downloads",
                        checked = autoAcceptFiles,
                        onCheckedChange = onToggleAutoAcceptFiles,
                    )
                    SettingSwitchRow(
                        title = "Auto Clipboard Sync",
                        subtitle = "Sync copied text across paired devices",
                        checked = autoClipboard,
                        onCheckedChange = onToggleAutoClipboard,
                    )
                    SettingSwitchRow(
                        title = "Linux Boot Alerts",
                        subtitle = "High-priority notification when PC boots",
                        checked = bootAlertsEnabled,
                        onCheckedChange = onToggleBootAlerts,
                    )
                }
            }
        }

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
                    Text("Internet Connect (Anywhere)", fontWeight = FontWeight.SemiBold)
                    Text(
                        text = "UPnP External: ${nodeInfo?.externalAddr ?: "Not mapped (using LAN or Relay)"}",
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    OutlinedTextField(
                        value = relayInput,
                        onValueChange = { relayInput = it },
                        label = { Text("Relay Server (host:51005)") },
                        placeholder = { Text("https://your-relay.onrender.com or host:51005") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Button(
                        onClick = { onSaveRelayAddr(relayInput) },
                        shape = CircleShape,
                        modifier = Modifier.synkroTapScale(),
                    ) {
                        Text("Save Relay")
                    }
                }
            }
        }

        if (nodeInfo != null) {
            item {
                Card(
                    shape = RoundedCornerShape(24.dp),
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text("Local Node", fontWeight = FontWeight.SemiBold)
                        Text("Name: ${nodeInfo.displayName}", style = MaterialTheme.typography.bodySmall)
                        Text("Listen: ${nodeInfo.listenAddr}", style = MaterialTheme.typography.bodySmall)
                        Text(
                            "Device ID: ${nodeInfo.deviceId}",
                            style = MaterialTheme.typography.labelSmall,
                            fontFamily = FontFamily.Monospace,
                        )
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
                    Text("Security & Advanced Controls", fontWeight = FontWeight.SemiBold)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text("Privileged Root Actions (su)", fontWeight = FontWeight.Medium)
                            Text(
                                text = "Allow Wi-Fi, Bluetooth, Airplane & NFC toggles from trusted peers",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        Switch(
                            checked = privilegedEnabled,
                            onCheckedChange = onTogglePrivileged,
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text("Remote Screen Lock", fontWeight = FontWeight.Medium)
                            Text(
                                text = if (accessibilityOn) "Accessibility service active" else "Enable Accessibility for remote lock",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        if (!accessibilityOn) {
                            FilledTonalButton(
                                onClick = { context.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) },
                                shape = CircleShape,
                                modifier = Modifier.synkroTapScale(),
                            ) { Text("Enable") }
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
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                        Text("Diagnostics & Audit Logs", fontWeight = FontWeight.SemiBold)
                        Text(
                            text = "Inspect mesh events and security audit trail on demand",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    FilledTonalButton(
                        onClick = { showLogsDialog = true },
                        shape = CircleShape,
                        modifier = Modifier.synkroTapScale(),
                    ) {
                        Text("View Logs")
                    }
                }
            }
        }

        item { Spacer(Modifier.height(16.dp)) }
    }

    if (showLogsDialog) {
        AlertDialog(
            onDismissRequest = { showLogsDialog = false },
            shape = RoundedCornerShape(24.dp),
            title = { Text("Diagnostics & Audit Logs") },
            text = {
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 380.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    item {
                        Text(
                            text = "Diagnostics (${diagnostics.size})",
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                    if (diagnostics.isEmpty()) {
                        item {
                            Text(
                                text = "No diagnostic entries yet.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    } else {
                        items(diagnostics.take(40)) { entry ->
                            Text(
                                text = "[${entry.level}] ${entry.message}",
                                style = MaterialTheme.typography.bodySmall,
                                fontFamily = FontFamily.Monospace,
                            )
                        }
                    }

                    item { Spacer(Modifier.height(8.dp)) }
                    item {
                        Text(
                            text = "Audit Events (${auditEvents.size})",
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                    items(auditEvents.take(25)) { ev ->
                        Text(
                            text = "${ev.eventType}: ${ev.details}",
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            },
            confirmButton = {
                OutlinedButton(
                    onClick = { showLogsDialog = false },
                    shape = CircleShape,
                    modifier = Modifier.synkroTapScale(),
                ) { Text("Close") }
            },
        )
    }
}

@Composable
private fun SettingSwitchRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Switch(checked = checked, onCheckedChange = onCheckedChange)
    }
}
