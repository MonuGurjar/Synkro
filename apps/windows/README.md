# SYNKRO for Windows (`apps/windows`)

Standalone Windows desktop app (`synkro-windows.exe`) and headless daemon (`synkro-node.exe`) with full cross-platform connectivity (LAN mDNS + Render WSS relay) and native Win32 control execution:

- **Mouse & Keyboard**: `SendInput` (`input.mouse_move`, `input.mouse_click`, `input.mouse_scroll`, `input.key_text`, `input.key_press`)
- **Media & Volume**: `VK_MEDIA_*`, `VK_VOLUME_*`, and `IAudioEndpointVolume` percentage slider
- **System & Power**: `LockWorkStation()`, `shutdown /s /r /h`, `SetSuspendState`, WMI monitor brightness, Night Light
- **Virtual Desktops**: `Ctrl + Win + Left/Right` (`workspace.switch`)
- **Apps**: Browser, Explorer, Windows Terminal, Calculator, Settings, Notepad
- **OS-Adaptive UI**: Automatically detects whether the connected peer is **Android**, **Linux**, or **Windows** and shows the tailored controls.

## Build on Windows

```powershell
cd apps\windows
.\build.ps1
```

Outputs `apps\windows\dist\synkro-windows.exe` and `apps\windows\dist\synkro-node.exe` (no extra runtime DLLs required).
