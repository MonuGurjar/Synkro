package dev.voidsynkro.synkro.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.automirrored.rounded.VolumeDown
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.Brightness6
import androidx.compose.material.icons.rounded.CameraAlt
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.KeyboardArrowLeft
import androidx.compose.material.icons.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Mouse
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.NotificationsOff
import androidx.compose.material.icons.rounded.OpenInBrowser
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.RingVolume
import androidx.compose.material.icons.rounded.ShowChart
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.material3.HorizontalDivider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.voidsynkro.synkro.ui.theme.synkroTapScale
import uniffi.synkro_ffi.SynkroTrustedPeer
import kotlin.math.roundToInt

@Composable
fun ControlPageScreen(
    section: String,
    trustedPeers: List<SynkroTrustedPeer>,
    initialSelectedPeerId: String,
    lastActionResult: String?,
    onSendRemoteAction: (deviceId: String, actionType: String, targetArg: String) -> Unit,
    onBack: () -> Unit,
) {
    val trustedOnly = remember(trustedPeers) { trustedPeers.filter { it.status == "trusted" } }
    var selectedPeerId by remember(trustedOnly, initialSelectedPeerId) {
        val preferred = initialSelectedPeerId.takeIf { id -> trustedOnly.any { it.deviceId == id } }
        mutableStateOf(
            preferred
                ?: trustedOnly.firstOrNull { it.online }?.deviceId
                ?: trustedOnly.firstOrNull()?.deviceId
                ?: ""
        )
    }

    var volumeSlider by remember { mutableFloatStateOf(50f) }
    var brightnessSlider by remember { mutableFloatStateOf(70f) }
    var keyText by remember { mutableStateOf("") }
    var urlText by remember { mutableStateOf("https://") }
    var lastMoveSentMs by remember { mutableLongStateOf(0L) }
    var accumDx by remember { mutableFloatStateOf(0f) }
    var accumDy by remember { mutableFloatStateOf(0f) }

    val enabled = selectedPeerId.isNotEmpty()
    val selectedPeer = remember(trustedOnly, selectedPeerId) {
        trustedOnly.firstOrNull { it.deviceId == selectedPeerId }
    }
    val targetPlatform = selectedPeer?.platform?.lowercase().orEmpty()
    val isAndroidTarget = targetPlatform.contains("android")
    val isWindowsTarget = targetPlatform.contains("windows")
    val targetOsLabel = when {
        isAndroidTarget -> "Android"
        isWindowsTarget -> "Windows PC"
        targetPlatform.contains("linux") -> "Linux PC"
        targetPlatform.isNotBlank() -> targetPlatform
        else -> "Unknown OS"
    }

    val pageTitle = when (section) {
        "Media" -> "Media & Volume"
        "Touchpad" -> "Touchpad & Keyboard"
        "System" -> "System & Power"
        "Apps" -> "Quick Actions & Apps"
        else -> section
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
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                IconButton(onClick = onBack, modifier = Modifier.synkroTapScale()) {
                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back")
                }
                Text(
                    text = pageTitle,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        // Compact Target Device Selector
        if (trustedOnly.isNotEmpty()) {
            item {
                LazyRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    items(trustedOnly, key = { it.deviceId }) { peer ->
                        FilterChip(
                            selected = peer.deviceId == selectedPeerId,
                            onClick = { selectedPeerId = peer.deviceId },
                            label = {
                                val osTag = when {
                                    peer.platform.contains("android", true) -> "Android"
                                    peer.platform.contains("windows", true) -> "Windows"
                                    peer.platform.contains("linux", true) -> "Linux"
                                    else -> peer.platform
                                }
                                Text(
                                    text = "${peer.displayName} • $osTag",
                                    maxLines = 1,
                                )
                            },
                            shape = CircleShape,
                            modifier = Modifier.synkroTapScale(),
                        )
                    }
                }
            }
        } else {
            item {
                Surface(
                    shape = RoundedCornerShape(16.dp),
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "Pair a device in Devices first.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            }
        }

        if (selectedPeer != null) {
            item {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = "UI Profile: $targetOsLabel (${if (selectedPeer.online) "Online" else "Offline"})",
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = MaterialTheme.colorScheme.onPrimaryContainer,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    )
                }
            }
        }

        if (!lastActionResult.isNullOrBlank() && section != "Touchpad") {
            item {
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.7f),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = lastActionResult,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        when (section) {
            "Media" -> {
                item {
                    ControlPanelCard(
                        icon = Icons.Rounded.MusicNote,
                        title = "Playback & Volume",
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceEvenly,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            FilledTonalIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.control", "previous") },
                                enabled = enabled,
                                modifier = Modifier.synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.Rounded.SkipPrevious, "Previous") }

                            FilledIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.control", "play_pause") },
                                enabled = enabled,
                                modifier = Modifier.size(56.dp).synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.Rounded.PlayArrow, "Play/Pause") }

                            FilledTonalIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.control", "stop") },
                                enabled = enabled,
                                modifier = Modifier.synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.Rounded.Stop, "Stop") }

                            FilledTonalIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.control", "next") },
                                enabled = enabled,
                                modifier = Modifier.synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.Rounded.SkipNext, "Next") }
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            FilledTonalIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.volume", "mute") },
                                enabled = enabled,
                                modifier = Modifier.synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.AutoMirrored.Rounded.VolumeOff, "Mute") }

                            FilledTonalIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.volume", "down") },
                                enabled = enabled,
                                modifier = Modifier.synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.AutoMirrored.Rounded.VolumeDown, "Vol -") }

                            Slider(
                                value = volumeSlider,
                                onValueChange = { volumeSlider = it },
                                onValueChangeFinished = {
                                    if (enabled) {
                                        onSendRemoteAction(selectedPeerId, "media.volume", volumeSlider.roundToInt().toString())
                                    }
                                },
                                valueRange = 0f..100f,
                                enabled = enabled,
                                modifier = Modifier.weight(1f),
                            )

                            FilledTonalIconButton(
                                onClick = { onSendRemoteAction(selectedPeerId, "media.volume", "up") },
                                enabled = enabled,
                                modifier = Modifier.synkroTapScale(enabled = enabled),
                            ) { Icon(Icons.AutoMirrored.Rounded.VolumeUp, "Vol +") }
                        }
                    }
                }
            }

            "Touchpad" -> {
                item {
                    ControlPanelCard(
                        icon = Icons.Rounded.Mouse,
                        title = "Touchpad",
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(200.dp)
                                .clip(RoundedCornerShape(18.dp))
                                .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                                .border(
                                    width = 1.dp,
                                    color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
                                    shape = RoundedCornerShape(18.dp),
                                )
                                .pointerInput(selectedPeerId, enabled) {
                                    if (!enabled) return@pointerInput
                                    detectTapGestures(
                                        onTap = { onSendRemoteAction(selectedPeerId, "input.mouse_click", "left") },
                                        onDoubleTap = { onSendRemoteAction(selectedPeerId, "input.mouse_click", "double") },
                                    )
                                }
                                .pointerInput(selectedPeerId, enabled) {
                                    if (!enabled) return@pointerInput
                                    detectDragGestures(
                                        onDragEnd = {
                                            val dx = accumDx.roundToInt()
                                            val dy = accumDy.roundToInt()
                                            if (dx != 0 || dy != 0) {
                                                onSendRemoteAction(selectedPeerId, "input.mouse_move", "$dx,$dy")
                                            }
                                            accumDx = 0f
                                            accumDy = 0f
                                        },
                                        onDragCancel = {
                                            accumDx = 0f
                                            accumDy = 0f
                                        },
                                        onDrag = { change, dragAmount ->
                                            change.consume()
                                            accumDx += dragAmount.x * 1.6f
                                            accumDy += dragAmount.y * 1.6f
                                            val now = System.currentTimeMillis()
                                            if (now - lastMoveSentMs >= 16L) {
                                                val dx = accumDx.roundToInt()
                                                val dy = accumDy.roundToInt()
                                                if (dx != 0 || dy != 0) {
                                                    onSendRemoteAction(selectedPeerId, "input.mouse_move", "$dx,$dy")
                                                    accumDx -= dx
                                                    accumDy -= dy
                                                    lastMoveSentMs = now
                                                }
                                            }
                                        }
                                    )
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = "Drag to move • Tap to click",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            ActionGridButton("Left Click", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.mouse_click", "left")
                            }
                            ActionGridButton("Right Click", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.mouse_click", "right")
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            ActionGridButton("Scroll Up", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.mouse_scroll", "up")
                            }
                            ActionGridButton("Scroll Down", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.mouse_scroll", "down")
                            }
                        }
                    }
                }

                item {
                    ControlPanelCard(
                        icon = Icons.Rounded.Computer,
                        title = "Keyboard",
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            OutlinedTextField(
                                value = keyText,
                                onValueChange = { keyText = it },
                                placeholder = { Text("Type text...") },
                                singleLine = true,
                                shape = RoundedCornerShape(14.dp),
                                modifier = Modifier.weight(1f),
                            )
                            Button(
                                onClick = {
                                    if (keyText.isNotEmpty()) {
                                        onSendRemoteAction(selectedPeerId, "input.key_text", keyText)
                                        keyText = ""
                                    }
                                },
                                enabled = enabled && keyText.isNotEmpty(),
                                shape = RoundedCornerShape(14.dp),
                                modifier = Modifier.height(52.dp).synkroTapScale(enabled = enabled && keyText.isNotEmpty()),
                            ) {
                                Icon(Icons.AutoMirrored.Rounded.Send, null, Modifier.size(18.dp))
                            }
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            ActionGridButton("Enter", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.key_press", "Return")
                            }
                            ActionGridButton("Backspace", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.key_press", "BackSpace")
                            }
                            ActionGridButton("Esc", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.key_press", "Escape")
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            ActionGridButton("Copy", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.key_press", "ctrl+c")
                            }
                            ActionGridButton("Paste", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.key_press", "ctrl+v")
                            }
                            ActionGridButton("Alt+Tab", enabled = enabled, modifier = Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "input.key_press", "Alt_L+Tab")
                            }
                        }
                    }
                }
            }

            "System" -> {
                item {
                    ControlPanelCard(
                        icon = Icons.Rounded.PowerSettingsNew,
                        title = "System & Power",
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Icon(Icons.Rounded.Brightness6, null, Modifier.size(20.dp))
                            Slider(
                                value = brightnessSlider,
                                onValueChange = { brightnessSlider = it },
                                onValueChangeFinished = {
                                    if (enabled) {
                                        onSendRemoteAction(
                                            selectedPeerId,
                                            "system.brightness",
                                            brightnessSlider.roundToInt().toString()
                                        )
                                    }
                                },
                                valueRange = 5f..100f,
                                enabled = enabled,
                                colors = SliderDefaults.colors(
                                    thumbColor = MaterialTheme.colorScheme.primary,
                                    activeTrackColor = MaterialTheme.colorScheme.primary,
                                ),
                                modifier = Modifier.weight(1f),
                            )
                            Text(
                                text = "${brightnessSlider.roundToInt()}%",
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }

                        if (isAndroidTarget) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Ring Phone", Icons.Rounded.RingVolume, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "device.ring", "")
                                }
                                ActionGridButton("Lock", Icons.Rounded.Lock, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "system.lock", "")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Normal", Icons.Rounded.RingVolume, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "media.volume", "ringer:normal")
                                }
                                ActionGridButton("Silent", Icons.Rounded.NotificationsOff, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "media.volume", "ringer:silent")
                                }
                            }
                            ActionGridButton("Toggle DND", Icons.Rounded.NotificationsOff, enabled, Modifier.fillMaxWidth()) {
                                onSendRemoteAction(selectedPeerId, "device.settings", "dnd:toggle")
                            }
                        } else {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton(
                                    if (isWindowsTarget) "Lock PC" else "Lock",
                                    Icons.Rounded.Lock,
                                    enabled,
                                    Modifier.weight(1f),
                                ) {
                                    onSendRemoteAction(selectedPeerId, "system.lock", "")
                                }
                                ActionGridButton("Wake", Icons.Rounded.PowerSettingsNew, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "system.power", "wake")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton(
                                    if (isWindowsTarget) "Sleep" else "Suspend",
                                    Icons.Rounded.Bedtime,
                                    enabled,
                                    Modifier.weight(1f),
                                ) {
                                    onSendRemoteAction(selectedPeerId, "system.power", "suspend")
                                }
                                ActionGridButton("Hibernate", Icons.Rounded.DarkMode, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "system.power", "hibernate")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Reboot", Icons.Rounded.Refresh, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "system.power", "reboot")
                                }
                                ActionGridButton(
                                    label = "Shutdown",
                                    icon = Icons.Rounded.PowerSettingsNew,
                                    enabled = enabled,
                                    danger = true,
                                    modifier = Modifier.weight(1f),
                                ) {
                                    onSendRemoteAction(selectedPeerId, "system.power", "shutdown")
                                }
                            }

                            HorizontalDivider(
                                color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f),
                                modifier = Modifier.padding(vertical = 4.dp),
                            )

                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Icon(Icons.Rounded.Computer, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.primary)
                                Text(
                                    text = if (isWindowsTarget) "Windows Hardware & Desktops" else "Hardware & Workspace",
                                    style = MaterialTheme.typography.titleSmall,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }

                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Toggle DND", Icons.Rounded.NotificationsOff, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "device.settings", "dnd:toggle")
                                }
                                ActionGridButton("Night Light", Icons.Rounded.DarkMode, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "device.settings", "night_light:toggle")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Prev Desktop", Icons.Rounded.KeyboardArrowLeft, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "workspace.control", "desktop:prev")
                                }
                                ActionGridButton("Next Desktop", Icons.Rounded.KeyboardArrowRight, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "workspace.control", "desktop:next")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Prev Slide", Icons.Rounded.SkipPrevious, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "input.control", "slide:prev")
                                }
                                ActionGridButton("Next Slide", Icons.Rounded.SkipNext, enabled, Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "input.control", "slide:next")
                                }
                            }

                            ActionGridButton(
                                label = if (isWindowsTarget) "Windows Telemetry" else "PC Telemetry",
                                icon = Icons.Rounded.ShowChart,
                                enabled = enabled,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                onSendRemoteAction(selectedPeerId, "device.read", "telemetry")
                            }
                        }
                    }
                }
            }

            "Apps" -> {
                item {
                    ControlPanelCard(
                        icon = Icons.Rounded.Apps,
                        title = "Quick Actions & Apps",
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            ActionGridButton("Ring Device", Icons.Rounded.RingVolume, enabled, Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "device.ring", "")
                            }
                            ActionGridButton("Screenshot", Icons.Rounded.CameraAlt, enabled, Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "system.screenshot", "save")
                            }
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            OutlinedTextField(
                                value = urlText,
                                onValueChange = { urlText = it },
                                label = { Text("Open URL") },
                                singleLine = true,
                                shape = RoundedCornerShape(14.dp),
                                modifier = Modifier.weight(1f),
                            )
                            Button(
                                onClick = { onSendRemoteAction(selectedPeerId, "system.open_url", urlText.trim()) },
                                enabled = enabled && urlText.startsWith("http"),
                                shape = RoundedCornerShape(14.dp),
                                modifier = Modifier.height(52.dp).synkroTapScale(enabled = enabled && urlText.startsWith("http")),
                            ) {
                                Icon(Icons.Rounded.OpenInBrowser, null, Modifier.size(18.dp))
                            }
                        }

                        if (!isAndroidTarget) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Browser", enabled = enabled, modifier = Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "apps.launch", "browser")
                                }
                                ActionGridButton("Terminal", enabled = enabled, modifier = Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "apps.launch", "terminal")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton(
                                    if (isWindowsTarget) "Explorer" else "Files",
                                    enabled = enabled,
                                    modifier = Modifier.weight(1f),
                                ) {
                                    onSendRemoteAction(selectedPeerId, "apps.launch", "files")
                                }
                                ActionGridButton("Settings", enabled = enabled, modifier = Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "apps.launch", "settings")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Music", enabled = enabled, modifier = Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "apps.launch", "music")
                                }
                                ActionGridButton(
                                    if (isWindowsTarget) "Notepad" else "Editor",
                                    enabled = enabled,
                                    modifier = Modifier.weight(1f),
                                ) {
                                    onSendRemoteAction(selectedPeerId, "apps.launch", "editor")
                                }
                            }
                        } else {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ActionGridButton("Dismiss Notifs", enabled = enabled, modifier = Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "notifications.control", "dismiss_all")
                                }
                                ActionGridButton("Silence Call", enabled = enabled, modifier = Modifier.weight(1f)) {
                                    onSendRemoteAction(selectedPeerId, "telecom.control", "silence_ringer")
                                }
                            }
                        }

                        HorizontalDivider(
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f),
                            modifier = Modifier.padding(vertical = 4.dp),
                        )

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            ActionGridButton("Uptime", Icons.Rounded.Terminal, enabled, Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "system.command", "uptime")
                            }
                            ActionGridButton("Memory", Icons.Rounded.Terminal, enabled, Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "system.command", "memory")
                            }
                            ActionGridButton("IP", Icons.Rounded.Terminal, enabled, Modifier.weight(1f)) {
                                onSendRemoteAction(selectedPeerId, "system.command", "ip")
                            }
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(14.dp)) }
    }
}

@Composable
private fun ControlPanelCard(
    icon: ImageVector,
    title: String,
    content: @Composable () -> Unit,
) {
    Card(
        shape = RoundedCornerShape(22.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f)),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(icon, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(20.dp))
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
            }
            content()
        }
    }
}

@Composable
private fun ActionGridButton(
    label: String,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
    danger: Boolean = false,
    onClick: () -> Unit,
) {
    val borderColor = if (danger) {
        MaterialTheme.colorScheme.error.copy(alpha = 0.55f)
    } else {
        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f)
    }
    val containerColor = if (danger) {
        MaterialTheme.colorScheme.errorContainer.copy(alpha = 0.28f)
    } else {
        MaterialTheme.colorScheme.surfaceContainerHigh
    }
    val contentColor = if (danger) {
        MaterialTheme.colorScheme.error
    } else {
        MaterialTheme.colorScheme.onSurface
    }

    OutlinedButton(
        onClick = onClick,
        enabled = enabled,
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, if (enabled) borderColor else borderColor.copy(alpha = 0.25f)),
        colors = ButtonDefaults.outlinedButtonColors(
            containerColor = containerColor,
            contentColor = contentColor,
        ),
        contentPadding = PaddingValues(horizontal = 10.dp, vertical = 10.dp),
        modifier = modifier
            .height(46.dp)
            .then(if (enabled) Modifier.synkroTapScale() else Modifier),
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, modifier = Modifier.size(16.dp))
            Spacer(Modifier.size(6.dp))
        }
        Text(
            text = label,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.labelLarge,
        )
    }
}
