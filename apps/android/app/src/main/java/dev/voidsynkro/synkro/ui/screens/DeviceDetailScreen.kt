package dev.voidsynkro.synkro.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.voidsynkro.synkro.ui.theme.synkroTapScale
import uniffi.synkro_ffi.SynkroTrustedPeer

private val ALL_CAPABILITIES = listOf(
    "device.read" to "Device Status & Telemetry",
    "clipboard.read" to "Read Clipboard",
    "clipboard.write" to "Write Clipboard",
    "files.send" to "Send Files",
    "files.receive" to "Receive Files",
    "notifications.read" to "Read Notifications",
    "notifications.send" to "Send Notifications & Ring",
    "notifications.control" to "Dismiss & Reply Notifications",
    "apps.launch" to "Apps, Media & Volume",
    "workspace.control" to "Workspaces & Windows",
    "device.settings" to "Brightness, DND, Torch & Radios",
    "input.control" to "Presentation, Mouse & Keyboard",
    "telecom.control" to "Call & SMS Hand-off",
    "device.alert" to "Find My Phone & Flash",
    "system.lock" to "Lock Screen",
    "system.power" to "Power & Wake-on-LAN",
    "workflow.execute" to "Automation Flows",
    "system.privileged" to "Privileged Opt-In Actions (Disabled by Default)",
)

@Composable
fun DeviceDetailScreen(
    peer: SynkroTrustedPeer?,
    onBack: () -> Unit,
    onPing: (String) -> Unit,
    onSetCapability: (deviceId: String, cap: String, granted: Boolean) -> Unit,
    onSetDevicePolicy: (deviceId: String, clipboardEnabled: Boolean, notificationEnabled: Boolean) -> Unit,
    onSetRemoteEndpoint: (deviceId: String, endpoint: String) -> Unit,
    onConnectViaRelay: (String) -> Unit,
    onRevoke: (String) -> Unit,
) {
    if (peer == null) {
        Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
            FilledTonalButton(
                onClick = onBack,
                shape = CircleShape,
                modifier = Modifier.synkroTapScale(),
            ) { Text("Back") }
            Spacer(Modifier.height(12.dp))
            Text("Device not found.")
        }
        return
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
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = peer.displayName,
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "${peer.platform} • ${if (peer.online) "Online" else "Offline"}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                FilledTonalButton(
                    onClick = { onPing(peer.deviceId) },
                    enabled = peer.online,
                    shape = CircleShape,
                    modifier = Modifier.synkroTapScale(),
                ) { Text("Ping") }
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
                    Text("Sync Policies", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("Clipboard Sync")
                        Switch(
                            checked = peer.clipboardSyncEnabled,
                            onCheckedChange = { onSetDevicePolicy(peer.deviceId, it, peer.notificationSyncEnabled) },
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("Notification Mirroring")
                        Switch(
                            checked = peer.notificationSyncEnabled,
                            onCheckedChange = { onSetDevicePolicy(peer.deviceId, peer.clipboardSyncEnabled, it) },
                        )
                    }
                }
            }
        }

        item {
            var remoteEp by remember(peer.deviceId, peer.remoteEndpoint) {
                mutableStateOf(peer.remoteEndpoint.orEmpty())
            }
            Card(
                shape = RoundedCornerShape(24.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("Internet Endpoint", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    OutlinedTextField(
                        value = remoteEp,
                        onValueChange = { remoteEp = it },
                        label = { Text("Remote host:port (DDNS / Tailscale / Public IP)") },
                        placeholder = { Text("home.duckdns.org:51001") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilledTonalButton(
                            onClick = { onSetRemoteEndpoint(peer.deviceId, remoteEp) },
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(),
                        ) { Text("Save Endpoint") }
                        if (!peer.online) {
                            OutlinedButton(
                                onClick = { onConnectViaRelay(peer.deviceId) },
                                shape = CircleShape,
                                modifier = Modifier.synkroTapScale(),
                            ) { Text("Connect Relay") }
                        }
                    }
                }
            }
        }

        item {
            Text(
                text = "Permissions",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
        }

        items(ALL_CAPABILITIES, key = { it.first }) { (cap, label) ->
            val granted = peer.capabilities.contains(cap)
            Card(
                shape = RoundedCornerShape(18.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(label, fontWeight = FontWeight.Medium)
                        Text(
                            text = cap,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(
                        checked = granted,
                        onCheckedChange = { onSetCapability(peer.deviceId, cap, it) },
                    )
                }
            }
        }

        item {
            Button(
                onClick = { onRevoke(peer.deviceId) },
                colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.error),
                shape = CircleShape,
                modifier = Modifier.fillMaxWidth().synkroTapScale(),
            ) {
                Text("Unpair / Revoke Device")
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
