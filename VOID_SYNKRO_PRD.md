# VOID / SYNKRO --- Product Requirements Document (PRD)

**Version:** 0.1\
**Status:** Draft / Engineering baseline\
**Product codename:** SYNKRO\
**Organization:** VOID\
**Repository:** `void-synkro`\
**Platforms:** Linux, Windows, Android\
**Document purpose:** Product definition, technical architecture,
implementation plan, acceptance criteria, and master build prompt for
engineering agents.

------------------------------------------------------------------------

## 1. Executive summary

SYNKRO is a local-first, cross-platform device orchestration and
automation ecosystem. It connects Linux computers, Windows computers,
and Android devices so they can discover one another, pair securely,
exchange data, expose selected device capabilities, and execute
user-authorized workflows across operating systems.

SYNKRO is not merely a file-transfer utility, remote desktop client, or
phone companion. It is a distributed device ecosystem with a shared
protocol and security model, native applications on each platform, and a
visual automation engine.

**Product principle:** One ecosystem. Every device. User-controlled
automation.

**Core architectural principle:** Devices are peers, not subordinates to
a permanently central machine. Local-network operation must remain
useful without a cloud account. Remote connectivity may use signaling
and relay infrastructure, but the cloud must not be required for core
LAN features.

### Product goals

1.  Securely discover and pair Linux, Windows, and Android devices.
2.  Maintain device presence and connection state.
3.  Transfer files in both directions with progress and resume support.
4.  Synchronize clipboard content with explicit per-device consent.
5.  Exchange selected notifications and device status where platform
    APIs permit.
6.  Execute narrowly scoped remote actions with capability-based
    authorization.
7.  Provide a visual, node-based automation editor and a distributed
    workflow runtime.
8.  Support local-network connectivity first, then internet connectivity
    through signaling, NAT traversal, and relay.
9.  Keep each platform's interface and integrations genuinely native.
10. Provide a foundation that can later support macOS, servers, and IoT
    nodes.

### Non-goals for the first MVP

-   Unrestricted remote control of any operating system.
-   Arbitrary remote shell access enabled by default.
-   A full remote desktop replacement.
-   Mandatory cloud accounts or cloud storage.
-   End-to-end synchronization of every operating-system setting.
-   A complete Android automation replacement for Tasker.
-   AI-driven autonomous execution of privileged operations.
-   macOS support in the first release.
-   A complex multi-user enterprise management system.

------------------------------------------------------------------------

## 2. Product identity and terminology

### Working brand

-   **Product:** SYNKRO
-   **Organization/ecosystem:** VOID
-   **Repository:** `void-synkro`
-   **Tagline:** "Your devices. Your network. Your rules."
-   **Category:** Distributed device orchestration and automation
    platform.

The name is a working name. Trademark, package-name, domain, and
repository availability must be checked before public launch.

### Product modules

  -----------------------------------------------------------------------
  Module                              Responsibility
  ----------------------------------- -----------------------------------
  Synkro Mesh                         Discovery, pairing, device
                                      identity, connectivity

  Synkro Sync                         Files, clipboard, notifications,
                                      selected data synchronization

  Synkro Control                      Authorized remote device operations

  Synkro Flow                         Visual workflow editor and
                                      automation runtime

  Synkro Guard                        Permissions, trust, audit logs,
                                      security policy

  Synkro Intelligence                 Optional AI-assisted workflow
                                      creation in a later phase
  -----------------------------------------------------------------------

### Terminology

-   **Node:** An installed SYNKRO instance on a device.
-   **Device identity:** A cryptographic identity associated with one
    installation.
-   **Paired device:** A node explicitly trusted by another node.
-   **Capability:** A permission to perform a specific operation.
-   **Workflow:** A versioned graph of triggers, conditions, and
    actions.
-   **Trigger node:** Starts a workflow when an event occurs.
-   **Condition node:** Evaluates whether execution should continue.
-   **Action node:** Performs an approved operation.
-   **Relay:** An optional service that forwards encrypted traffic when
    direct connectivity fails.
-   **Agent/daemon:** Background process responsible for networking and
    execution.
-   **UI client:** Native user interface communicating with the local
    agent.

------------------------------------------------------------------------

## 3. Target users and use cases

### Primary users

1.  Developers using Linux, Windows, and Android devices.
2.  Power users who want device-to-device workflows.
3.  Users who move files, links, text, and notifications between
    devices.
4.  Users who want to control selected functions of their own devices
    remotely.
5.  Users who prefer local-first software and transparent permissions.

### Core user stories

-   As a user, I can discover nearby SYNKRO devices on my local network.
-   As a user, I can pair devices after verifying a pairing request.
-   As a user, I can see which paired devices are online.
-   As a user, I can send a file to another paired device.
-   As a user, I can receive files into a chosen destination.
-   As a user, I can resume a transfer after a connection interruption.
-   As a user, I can enable clipboard sharing for selected trusted
    devices.
-   As a user, I can revoke a device and prevent it from performing
    further operations.
-   As a user, I can create a workflow visually.
-   As a user, I can choose which node detects a trigger and which node
    performs an action.
-   As a user, I can inspect workflow execution history and errors.
-   As a user, I can use core LAN functionality when the internet is
    unavailable.

------------------------------------------------------------------------

## 4. Product scope and release strategy

### Release 0.1 --- Mesh foundation

Required: - Rust workspace and shared protocol. - Device identity and
key storage abstraction. - Local discovery. - Secure pairing. -
Authenticated device-to-device connection. - Device presence and
status. - Linux node prototype. - Android node prototype. - Windows node
prototype. - Minimal device dashboard. - Device revocation.

Exit criteria: - At least one Linux, one Windows, and one Android device
can be paired. - Each paired node can identify and authenticate the
other. - Devices appear in the dashboard with accurate online/offline
state. - Revoked devices cannot reconnect using their old trust
relationship. - A local network outage does not corrupt stored pairing
state.

### Release 0.2 --- Everyday synchronization

Required: - File send/receive. - Chunked transfer. - Resume after
interruption. - Transfer progress and history. - Clipboard
synchronization with opt-in permissions. - Notification delivery between
supported platforms. - Device status (battery/network/availability where
supported).

### Release 0.3 --- Authorized device control

Required: - Approved application launch actions. - Lock action where
supported. - Sleep/suspend action where supported. - User-approved
screen capture/session requests. - Permission management UI. - Audit
records for sensitive actions. - No default arbitrary shell execution.

### Release 0.4 --- Synkro Flow

Required: - Versioned workflow schema. - Visual node editor. - Trigger
registry. - Condition evaluator. - Action registry. - Per-node
execution. - Cross-device action requests. - Workflow validation. -
Execution logs, cancellation, timeouts, and bounded retries. -
Import/export workflow definitions.

### Release 0.5 --- Remote connectivity

Required: - Signaling service. - Connectivity negotiation. - NAT
traversal attempts. - Authenticated relay fallback. - Relay rate limits
and quotas. - Optional push-notification support. - LAN-only mode
remains functional.

### Release 1.0 --- Production baseline

Required: - Signed application packages and update process. - Security
review. - Compatibility testing. - Crash diagnostics with opt-in. -
Documentation and troubleshooting. - Backup/export and device recovery
guidance. - Performance and resource-use targets validated on
representative hardware.

------------------------------------------------------------------------

## 5. Functional requirements

Priority definitions: - **P0:** Required for the first usable release. -
**P1:** Required for the next major feature release. - **P2:** Later
enhancement.

### 5.1 Device discovery and identity

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  DEV-001                 Each installation       P0
                          creates a unique device 
                          identifier.             

  DEV-002                 Each installation       P0
                          creates a cryptographic 
                          identity key pair.      

  DEV-003                 Nodes advertise service P0
                          presence on the local   
                          network using           
                          mDNS/DNS-SD.            

  DEV-004                 Discovery must not      P0
                          automatically trust or  
                          pair a discovered       
                          device.                 

  DEV-005                 Users can assign a      P0
                          display name to their   
                          device.                 

  DEV-006                 Device records include  P0
                          platform, app version,  
                          protocol version, and   
                          supported capabilities. 

  DEV-007                 Users can view paired,  P0
                          online, offline, and    
                          unavailable devices.    

  DEV-008                 Users can revoke a      P0
                          paired device.          

  DEV-009                 The system handles      P1
                          duplicate device names  
                          without identity        
                          collisions.             

  DEV-010                 Device metadata         P1
                          exposure during         
                          discovery is minimized. 
  -----------------------------------------------------------------------

### 5.2 Pairing and trust

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  PAIR-001                Pairing requires        P0
                          explicit user approval. 

  PAIR-002                Pairing supports        P0
                          QR-code or short-code   
                          verification.           

  PAIR-003                Both nodes authenticate P0
                          the peer identity.      

  PAIR-004                Pairing stores the peer P0
                          public identity and     
                          granted capabilities.   

  PAIR-005                A revoked device is     P0
                          denied future           
                          authenticated           
                          operations.             

  PAIR-006                Pairing requests        P0
                          expire.                 

  PAIR-007                Users can inspect and   P1
                          change a device's       
                          permissions.            

  PAIR-008                Key rotation and        P1
                          recovery procedures are 
                          documented.             
  -----------------------------------------------------------------------

### 5.3 Connectivity

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  NET-001                 Nodes establish direct  P0
                          connections on a        
                          reachable LAN.          

  NET-002                 Transport uses          P0
                          authenticated           
                          encryption.             

  NET-003                 Connection interruption P0
                          is detected and         
                          surfaced.               

  NET-004                 Nodes reconnect with    P0
                          bounded exponential     
                          backoff and jitter.     

  NET-005                 The protocol supports   P0
                          version negotiation.    

  NET-006                 Network changes trigger P1
                          connection              
                          re-evaluation.          

  NET-007                 Internet connectivity   P1
                          supports signaling and  
                          NAT traversal.          

  NET-008                 A relay is used when    P1
                          direct connectivity     
                          cannot be established.  

  NET-009                 LAN functionality works P0
                          without internet        
                          access.                 

  NET-010                 The system exposes      P1
                          connection diagnostics  
                          without leaking         
                          secrets.                
  -----------------------------------------------------------------------

### 5.4 File transfer

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  FILE-001                A user can send a file  P0
                          to a paired device.     

  FILE-002                A receiving user can    P0
                          approve or reject an    
                          incoming transfer.      

  FILE-003                Transfers show          P0
                          progress, speed, size,  
                          and status.             

  FILE-004                Transfers use bounded   P0
                          chunks/streams and do   
                          not load entire large   
                          files into memory.      

  FILE-005                Interrupted transfers   P1
                          can resume safely.      

  FILE-006                The receiver chooses or P0
                          configures a            
                          destination folder.     

  FILE-007                Filename/path           P0
                          validation prevents     
                          traversal and unsafe    
                          destinations.           

  FILE-008                Conflicting destination P0
                          files are never         
                          silently overwritten.   

  FILE-009                Transfer history is     P1
                          stored locally.         

  FILE-010                File integrity is       P0
                          verified after          
                          transfer.               
  -----------------------------------------------------------------------

### 5.5 Clipboard synchronization

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  CLIP-001                Clipboard sync is       P0
                          disabled until          
                          explicitly enabled.     

  CLIP-002                Users can               P0
                          enable/disable sharing  
                          per paired device.      

  CLIP-003                The first release       P0
                          supports plain text.    

  CLIP-004                Clipboard updates       P0
                          include origin and      
                          unique update           
                          identifiers.            

  CLIP-005                The system prevents     P0
                          synchronization loops.  

  CLIP-006                Users can exclude       P1
                          sensitive applications  
                          or disable sync         
                          temporarily where       
                          platform support        
                          permits.                

  CLIP-007                Rich text and images    P2
                          are later enhancements. 
  -----------------------------------------------------------------------

### 5.6 Notifications and device status

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  NOTIF-001               Notification forwarding P1
                          is opt-in.              

  NOTIF-002               Users can configure     P1
                          allowed notification    
                          sources where           
                          supported.              

  NOTIF-003               Notification actions    P2
                          are only exposed when   
                          safely supported by the 
                          source platform.        

  STATUS-001              Nodes report basic      P0
                          online/availability     
                          status.                 

  STATUS-002              Battery and charging    P1
                          state are reported      
                          where available.        

  STATUS-003              Network type/connection P1
                          state is reported where 
                          available.              

  STATUS-004              Status collection is    P1
                          minimized and           
                          configurable.           
  -----------------------------------------------------------------------

### 5.7 Remote control

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  CTRL-001                Remote operations are   P1
                          represented as typed,   
                          validated actions.      

  CTRL-002                Every action is checked P1
                          against the requesting  
                          device's capabilities.  

  CTRL-003                Sensitive actions can   P1
                          require local           
                          confirmation.           

  CTRL-004                Application launch is   P1
                          restricted to approved  
                          platform adapters and   
                          validated arguments.    

  CTRL-005                Lock/suspend operations P1
                          are supported only      
                          where the platform      
                          adapter can safely      
                          implement them.         

  CTRL-006                Arbitrary shell         P0
                          execution is disabled   
                          by default and excluded 
                          from the MVP.           

  CTRL-007                Screen capture requires P1
                          platform permission and 
                          visible user consent    
                          where required.         

  CTRL-008                Sensitive actions are   P1
                          recorded in an audit    
                          log.                    
  -----------------------------------------------------------------------

### 5.8 Visual automation --- Synkro Flow

  -----------------------------------------------------------------------
  ID                      Requirement             Priority
  ----------------------- ----------------------- -----------------------
  FLOW-001                Users can create a      P1
                          workflow using visual   
                          nodes and edges.        

  FLOW-002                Workflow definitions    P1
                          are versioned and       
                          platform-independent.   

  FLOW-003                The editor supports     P1
                          triggers, conditions,   
                          actions, and outputs.   

  FLOW-004                Workflows can target a  P1
                          specific paired device. 

  FLOW-005                Every action is         P1
                          authorized by the       
                          target device.          

  FLOW-006                Invalid workflows       P1
                          cannot be activated.    

  FLOW-007                Workflow runs have      P1
                          unique IDs and          
                          execution states.       

  FLOW-008                Execution has timeouts, P1
                          bounded retries,        
                          cancellation, and       
                          failure handling.       

  FLOW-009                Users can inspect       P1
                          execution history.      

  FLOW-010                Users can enable,       P1
                          disable, duplicate,     
                          import, and export      
                          workflows.              

  FLOW-011                Workflows do not bypass P0
                          platform permission     
                          prompts or OS           
                          restrictions.           

  FLOW-012                A workflow can continue P1
                          safely when a target    
                          device is offline,      
                          according to its        
                          configured failure      
                          policy.                 
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 6. User experience requirements

### 6.1 Main navigation

Suggested desktop navigation:

-   Overview
-   Devices
-   Transfers
-   Clipboard
-   Notifications
-   Automation
    -   Workflows
    -   Templates
    -   Execution history
-   System
    -   Permissions
    -   Network
    -   Settings

Android should prioritize: - Device overview - Quick actions -
Transfers - Clipboard - Notifications - Workflow list and manual
triggers - Pairing and permissions

The first Android release does not need a full desktop-grade node
editor.

### 6.2 Visual design

Design direction: - Minimal, professional developer-tool aesthetic. -
Charcoal/neutral surfaces, restrained borders, clear typography. - One
accent color, not a generic blue-purple gradient. - Strong hierarchy and
generous spacing. - Avoid crowded dashboards and decorative charts. -
Make connection state and permission state obvious. - Accessibility:
keyboard navigation, readable contrast, scalable text, screen-reader
labels.

### 6.3 Required screens

1.  First-run setup.
2.  Device dashboard.
3.  Nearby devices / pairing.
4.  Device details.
5.  Permissions and trust.
6.  File transfer panel.
7.  Transfer history.
8.  Clipboard settings/history.
9.  Notification settings.
10. Remote actions panel.
11. Workflow list.
12. Visual workflow editor.
13. Workflow execution detail.
14. Network diagnostics.
15. General settings and about.

------------------------------------------------------------------------

## 7. Technical architecture

### 7.1 Architecture overview

Use a hybrid native architecture:

-   Shared Rust engine for protocol, identity, networking, events,
    synchronization primitives, workflow runtime, and authorization
    logic.
-   Native UI and platform adapters for each operating system.
-   A background agent/daemon separate from the UI.
-   Direct peer-to-peer communication by default.
-   Optional cloud signaling and relay for remote connectivity.

### 7.2 Platform technology choices

  -----------------------------------------------------------------------
  Platform/layer          Technology              Notes
  ----------------------- ----------------------- -----------------------
  Shared core             Rust                    Workspace of small,
                                                  testable crates

  Async runtime           Tokio                   Async tasks and I/O

  Desktop Linux UI        Qt 6 + QML              Native desktop UI;
                                                  integrate with KDE
                                                  first

  Linux daemon            Rust                    User-level systemd
                                                  service

  Windows UI              C# + WinUI 3            Native Windows
                                                  interface

  Windows agent           Rust initially or C#    Per-user agent first
                          host around Rust core   

  Android UI              Kotlin + Jetpack        Native Android UI
                          Compose                 

  Android lifecycle       Kotlin                  Respect Android
                          services/WorkManager    background limits

  Rust/Kotlin bridge      UniFFI or JNI           Use only where shared
                                                  Rust code materially
                                                  helps

  Transport               QUIC via Quinn          Reliable streams and
                                                  optional datagrams

  Security transport      TLS 1.3 via rustls      Authenticated encrypted
                                                  connections

  Discovery               mDNS/DNS-SD             LAN discovery only;
                                                  discovery is not trust

  Serialization           Protocol Buffers        Versioned message
                                                  contracts

  Local storage           SQLite                  Per-device local
                                                  database

  Rust DB layer           SQLx or rusqlite        Choose one and
                                                  standardize

  Workflow format         Versioned JSON schema   Validated before
                                                  execution

  CI                      GitHub Actions          Linux, Windows, Android
                                                  build/test jobs
  -----------------------------------------------------------------------

Do not force all platform integrations into Rust. Use Rust for shared
logic and Kotlin/C#/Qt/platform APIs where native integration is better.

### 7.3 Runtime topology

Each device contains:

1.  **Native UI:** User interaction and configuration.
2.  **Local agent:** Network connections, device state, event handling,
    sync and workflow execution.
3.  **Platform adapters:** Translate OS events and actions into shared
    internal interfaces.
4.  **Local database:** Device trust, settings, workflow definitions,
    transfer state and audit metadata.
5.  **Shared core:** Protocol, identity, authorization, networking and
    common runtime logic.

The UI must communicate with the local agent through a defined IPC
interface. It must not independently implement device networking.

### 7.4 Suggested Rust crates

-   `synkro-core`
-   `synkro-protocol`
-   `synkro-network`
-   `synkro-discovery`
-   `synkro-identity`
-   `synkro-security`
-   `synkro-events`
-   `synkro-sync`
-   `synkro-files`
-   `synkro-automation`
-   `synkro-storage`
-   `synkro-ipc`
-   `synkro-ffi`

Keep dependency direction explicit. Protocol must not depend on UI or OS
adapters. Security authorization must be enforced by the target agent,
not only by the sender's UI.

------------------------------------------------------------------------

## 8. Network and protocol design

### 8.1 Synkro Protocol (SKP)

Create a documented, versioned application protocol called **Synkro
Protocol (SKP)**.

Initial protocol version: `1`.

Use Protocol Buffers for typed messages. Use a consistent envelope
containing: - Protocol version. - Message ID. - Request/correlation ID
where applicable. - Source device ID. - Destination device ID. - Message
type. - Creation/expiry metadata where relevant. - Typed payload.

Do not trust timestamps as the sole replay defense. Use nonces, unique
IDs, expiration, request state, and idempotency controls as appropriate.

### 8.2 Message families

-   Handshake and version negotiation.
-   Pairing and trust.
-   Device status and presence.
-   File transfer.
-   Clipboard updates.
-   Notification events.
-   Remote action requests/results.
-   Workflow events and execution.
-   Diagnostics and errors.

### 8.3 Logical channels

  Channel     Purpose
  ----------- --------------------------------------------
  Control     Handshake, pairing, device state, commands
  Events      Trigger and notification events
  Files       File metadata and chunk transfer
  Clipboard   Clipboard updates
  Telemetry   Low-sensitivity device status
  Screen      Optional real-time screen stream

Use reliable QUIC streams for operations that must arrive intact.
Consider QUIC datagrams only for appropriate time-sensitive,
loss-tolerant data. Screen streaming may later use a dedicated media
transport such as WebRTC.

### 8.4 Connectivity sequence

1.  Discover peer over mDNS on LAN.
2.  Verify that the peer is already paired or begin explicit pairing.
3.  Establish authenticated encrypted transport.
4.  Negotiate protocol version and capabilities.
5.  Authorize each requested operation.
6.  Maintain connection state and heartbeat.
7.  Reconnect with bounded exponential backoff and jitter.
8.  For remote connectivity, use signaling and attempt direct
    connectivity.
9.  Use an authenticated relay if direct connectivity fails.

QUIC does not by itself solve NAT traversal. NAT traversal and relay are
separate engineering workstreams.

### 8.5 Cloud services

Cloud components are optional and should be introduced after LAN
communication is stable:

-   Account/device registration (optional).
-   Signaling.
-   Presence (optional).
-   NAT traversal coordination.
-   Encrypted relay forwarding.
-   Push notification coordination if needed.
-   Optional encrypted configuration backup.

The relay should forward opaque encrypted payloads wherever feasible. It
must not need file contents, clipboard contents, or workflow secrets.

------------------------------------------------------------------------

## 9. Security and privacy requirements

Security is a foundational product requirement.

### 9.1 Identity and cryptography

-   Generate a unique identity key for each node.
-   Keep private keys on the device.
-   Use established cryptographic libraries and protocols.
-   Use authenticated transport with modern TLS.
-   Verify peer identity during pairing and connection.
-   Never invent cryptographic primitives.
-   Document key rotation, revocation, recovery, and backup behavior.

Platform key storage: - Linux: Secret Service or KWallet integration
where available; protect fallback storage appropriately. - Windows:
DPAPI/Windows CNG. - Android: Android Keystore.

Ed25519 may be used for identity signatures where supported by the
chosen libraries. Use established key derivation and authenticated
encryption implementations rather than custom cryptography.

### 9.2 Capability-based permissions

Example capabilities:

-   `device.read`
-   `clipboard.read`
-   `clipboard.write`
-   `files.send`
-   `files.receive`
-   `notifications.read`
-   `notifications.send`
-   `apps.launch`
-   `system.lock`
-   `system.power`
-   `screen.capture`
-   `workflow.execute`

Every action must be checked by the target device against: 1.
Authenticated device identity. 2. Granted capability. 3. Current local
policy. 4. User-confirmation requirement. 5. Platform availability and
OS permission state.

Pairing does not grant every permission.

### 9.3 Dangerous operations

-   Arbitrary shell execution is disabled by default and excluded from
    MVP.
-   Never expose unrestricted filesystem access.
-   Never allow remote privilege escalation.
-   Never silently capture screens.
-   Never bypass OS permission prompts.
-   Never execute untrusted workflow scripts.
-   Validate application IDs, paths, arguments, and file destinations.
-   Use allowlists and typed actions instead of free-form commands.
-   Require confirmation for destructive or high-impact actions unless
    the user has explicitly configured a narrowly scoped policy.

### 9.4 Threat model

  -----------------------------------------------------------------------
  Threat                              Mitigation
  ----------------------------------- -----------------------------------
  Unauthorized pairing                Explicit approval and verification
                                      code

  Stolen device                       Per-device revocation

  Malicious LAN peer                  Authenticated encryption and
                                      identity verification

  Replay attack                       Nonces, expiry, unique IDs,
                                      idempotency

  Compromised relay                   Opaque encrypted forwarding

  Malicious workflow                  Schema validation, capability
                                      checks, no arbitrary scripts

  Malicious file/path                 Safe destination, path validation,
                                      integrity checks

  Excessive command access            Typed actions and least privilege

  Key theft                           OS-protected key storage

  Resource exhaustion                 Rate limits, bounded queues and
                                      transfer quotas
  -----------------------------------------------------------------------

### 9.5 Privacy defaults

-   LAN-first operation.
-   No analytics by default.
-   No cloud account required for LAN pairing.
-   Clipboard sync off by default.
-   Notification access off by default.
-   Screen capture off by default.
-   Explicit file receive approval.
-   Local audit history.
-   User-visible device revocation.
-   Clear explanation of permissions and data flows.

------------------------------------------------------------------------

## 10. Operating-system integration details

### 10.1 Linux

Initial target: Arch Linux/Garuda, then Ubuntu and Fedora.

Integrations: - D-Bus for desktop services. - systemd user service for
daemon lifecycle. - KDE Plasma notifications and shortcuts. - XDG
Desktop Portals for supported user-mediated access. - NetworkManager for
network events. - UPower for battery/power status. - MPRIS for media
controls. - BlueZ as an optional Bluetooth integration. - Polkit for
narrowly scoped privileged operations.

Requirements: - Do not require root for normal operation. - Install a
user-level daemon. - Do not assume KDE is the only desktop. - Keep
KDE-specific code in an adapter. - Support a graceful no-systemd or
limited-desktop fallback where practical.

### 10.2 Windows

Initial target: Windows 10/11, with feature availability detected at
runtime.

Integrations: - WinUI 3 / Windows App SDK for UI. - Win32 and WinRT APIs
for system integration. - Windows notifications. - Named Pipes for
UI-agent IPC. - Windows Startup integration. - Task Scheduler where
appropriate. - Windows.Graphics.Capture for consent-based screen
capture. - Controlled PowerShell integration only in a later,
permission-gated feature.

Requirements: - Start with a per-user agent. - Keep UI and agent
separate. - Do not use a privileged Windows service for ordinary
user-session functionality. - Use MSIX or another signed, maintainable
installer. - Handle Windows firewall prompts and network profiles
clearly.

### 10.3 Android

Initial target: Android 10+ where feasible; use feature detection for
newer APIs.

Integrations: - Kotlin + Jetpack Compose. - Companion Device Manager
where appropriate. - WorkManager for deferrable jobs. - Foreground
services only for qualifying ongoing user-visible tasks. - Android
Keystore for keys. - Storage Access Framework for user-selected files. -
NotificationListenerService only after explicit user grant. - Quick
Settings Tile for quick actions. - MediaSession for media controls. -
MediaProjection for user-approved screen capture. - AccessibilityService
only for a clearly justified, user-enabled accessibility feature and
compliant use.

Requirements: - Respect Doze, background execution, battery optimization
and foreground-service restrictions. - Do not promise an always-on
connection under all Android conditions. - Support reconnect and
deferred work. - Use visible notifications for ongoing operations when
required. - Avoid excessive battery usage. - Do not use Accessibility
APIs as a hidden remote-control backdoor.

------------------------------------------------------------------------

## 11. Synkro Flow --- visual automation specification

### 11.1 Workflow execution model

A workflow is a directed graph with: - Trigger nodes. - Condition
nodes. - Action nodes. - Optional delay/schedule nodes. -
Success/failure branches. - Explicit target device selection.

The workflow editor is a UI. The workflow runtime is a separate engine.
Never make the editor responsible for execution.

### 11.2 Initial node library

Triggers: - Device connected/disconnected. - File created. - Clipboard
changed. - Battery threshold crossed. - Network changed. - Scheduled
time. - Manual trigger. - Notification received where supported and
permitted.

Conditions: - Device identity/platform. - Device online. - Battery
percentage. - File extension/type. - Network name/type. - Time window. -
AND/OR/NOT.

Actions: - Send notification. - Transfer file. - Update clipboard. -
Launch approved application. - Lock device. - Suspend device. - Execute
a predefined safe action. - Start another workflow. - Request
screen-sharing session.

### 11.3 Runtime requirements

-   Validate workflow schema before activation.
-   Validate node types and edge compatibility.
-   Check target-device capabilities at execution time.
-   Use unique workflow-run IDs.
-   Record node-level execution state.
-   Support cancellation and timeout.
-   Use bounded retries with backoff.
-   Prevent duplicate actions with idempotency keys.
-   Define behavior for offline targets.
-   Do not run arbitrary code from workflow definitions.
-   Keep secrets out of exported workflow files.
-   Ask the target device to authorize each remote action.

### 11.4 Distributed execution

Each node runs a local event/action runtime.

Example: 1. Linux detects a new screenshot. 2. Linux evaluates the
workflow trigger and conditions. 3. Linux requests a transfer to
Android. 4. Android validates the request and its local permission
policy. 5. Android receives the file into the configured safe
destination. 6. Android reports the result. 7. Linux records the
workflow result.

The trigger-owning node coordinates the workflow, but the target node
remains authoritative for its own permissions and operations.

### 11.5 Workflow schema

Use a versioned JSON schema. The following is illustrative, not a final
schema contract:

``` json
{
  "id": "workflow_001",
  "schema_version": 1,
  "name": "Screenshot Sync",
  "enabled": false,
  "trigger": {
    "type": "file.created",
    "source_device": "linux-node-id",
    "config": {
      "folder": "user-selected-folder"
    }
  },
  "conditions": [
    {
      "type": "file.extension",
      "operator": "in",
      "value": ["png", "jpg"]
    }
  ],
  "actions": [
    {
      "type": "file.transfer",
      "target_device": "android-node-id",
      "config": {
        "destination": "Pictures/Synkro"
      }
    },
    {
      "type": "notification.send",
      "target_device": "android-node-id",
      "config": {
        "message": "Screenshot received"
      }
    }
  ],
  "failure_policy": {
    "offline_target": "queue_with_expiry",
    "max_retries": 3
  }
}
```

The final schema must define node IDs, graph edges, data types,
validation, version migration, secrets handling, failure policies and
execution semantics.

------------------------------------------------------------------------

## 12. Data model

Use SQLite per node. Avoid introducing a distributed database in the
MVP.

Suggested tables:

-   `local_device`
-   `trusted_devices`
-   `device_capabilities`
-   `device_connections`
-   `workflow_definitions`
-   `workflow_versions`
-   `workflow_runs`
-   `workflow_node_runs`
-   `file_transfers`
-   `clipboard_events`
-   `notification_events`
-   `sync_state`
-   `audit_events`
-   `schema_migrations`

Data rules: - Store only necessary metadata. - Do not store file
contents in the database. - Avoid storing clipboard contents in
persistent history by default. - Keep secrets out of logs. - Use
migrations. - Use transactional updates for transfer/workflow state. -
Define retention and deletion behavior.

Synchronization rules: - Do not use wall-clock timestamps as the only
conflict-resolution mechanism. - Use per-record revisions or version
vectors where necessary. - Make operations idempotent. - Define conflict
behavior explicitly. - Never silently overwrite files. - Prevent
clipboard echo loops using origin and update IDs.

------------------------------------------------------------------------

## 13. Repository structure

Recommended monorepo: `void-synkro`

``` text
void-synkro/
├── apps/
│   ├── linux/
│   │   ├── ui/
│   │   ├── daemon/
│   │   ├── integrations/
│   │   │   ├── dbus/
│   │   │   ├── kde/
│   │   │   ├── systemd/
│   │   │   ├── network/
│   │   │   └── power/
│   │   └── packaging/
│   ├── windows/
│   │   ├── ui/
│   │   ├── agent/
│   │   ├── integrations/
│   │   └── packaging/
│   └── android/
│       ├── app/
│       ├── core/
│       ├── services/
│       ├── integrations/
│       └── ui/
├── crates/
│   ├── synkro-core/
│   ├── synkro-protocol/
│   ├── synkro-network/
│   ├── synkro-discovery/
│   ├── synkro-identity/
│   ├── synkro-security/
│   ├── synkro-events/
│   ├── synkro-sync/
│   ├── synkro-files/
│   ├── synkro-automation/
│   ├── synkro-storage/
│   ├── synkro-ipc/
│   └── synkro-ffi/
├── protocol/
│   ├── protobuf/
│   ├── schemas/
│   └── compatibility/
├── cloud/
│   ├── signaling/
│   ├── relay/
│   ├── account-api/
│   └── deployment/
├── docs/
│   ├── architecture/
│   ├── security/
│   ├── protocols/
│   ├── product/
│   └── development/
├── tests/
│   ├── integration/
│   ├── networking/
│   ├── security/
│   └── cross-platform/
├── tools/
│   ├── codegen/
│   ├── dev-scripts/
│   └── protocol-test/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── CONTRIBUTING.md
├── SECURITY.md
└── LICENSE
```

### Dependency boundaries

-   `synkro-protocol` contains message contracts and has no UI
    dependency.
-   `synkro-network` handles transport only.
-   `synkro-security` owns identity verification and authorization
    policy.
-   `synkro-automation` evaluates workflows through registered
    interfaces.
-   Platform adapters translate OS events into shared events.
-   The UI communicates with the local agent over IPC.
-   The target agent always enforces its own permissions.

------------------------------------------------------------------------

## 14. Testing and quality strategy

### Unit tests

-   Protocol encoding/decoding.
-   Schema validation.
-   Identity and trust logic.
-   Permission decisions.
-   Workflow graph validation.
-   Retry and timeout logic.
-   File chunk and integrity logic.
-   Clipboard loop prevention.

### Integration tests

-   Linux ↔ Windows.
-   Linux ↔ Android.
-   Windows ↔ Android.
-   All three nodes simultaneously.
-   Pairing and revocation.
-   File transfer and resume.
-   Clipboard synchronization.
-   Connection loss and reconnect.
-   Workflow trigger-to-action.
-   Relay fallback when implemented.

### Security tests

-   Unpaired peer attempts an operation.
-   Revoked device reconnects.
-   Peer requests an ungranted capability.
-   Expired/replayed request is rejected.
-   Malformed protocol payload.
-   Path traversal filename.
-   Oversized message or transfer.
-   Workflow requests a forbidden action.
-   Relay cannot inspect application payloads.

### Platform tests

-   Linux KDE Plasma and at least one non-KDE desktop.
-   Windows 10/11 supported configurations.
-   Android background/Doze behavior.
-   Permission denied and permission revoked.
-   App process killed and restarted.
-   Network changes and airplane mode.

### Initial performance goals

These are engineering targets to validate, not guaranteed claims: - Idle
agent should have low CPU use. - Memory usage should remain bounded. -
Large transfers should stream in chunks. - Reconnect should not create
unbounded retry loops. - Event queues should have backpressure. -
Android battery usage should be measured on real hardware. - UI should
remain responsive during transfers and workflow execution.

------------------------------------------------------------------------

## 15. Packaging, release and CI/CD

### Linux

-   Build native packages for Arch first.
-   Provide a user-level systemd service.
-   Later provide AppImage/Flatpak or distro packages as appropriate.
-   Sign release artifacts where practical.

### Windows

-   Build signed MSIX packages where feasible.
-   Keep the agent and UI lifecycle independent.
-   Test installer, upgrade, rollback and uninstall behavior.

### Android

-   Build signed APK for internal testing.
-   Publish AAB if distributing through Google Play.
-   Test foreground service and notification behavior on real devices.
-   Document all special-access permissions.

### CI

GitHub Actions should: - Run Rust formatting and lint checks. - Run Rust
unit tests. - Compile Linux and Windows targets. - Run Android Gradle
checks. - Validate protobuf/schema compatibility. - Build release
artifacts. - Run integration tests where runners and devices permit. -
Publish artifacts only from approved release tags.

Do not claim cross-platform support merely because code compiles.
Maintain a tested platform/version matrix.

------------------------------------------------------------------------

## 16. Development environment and constraints

Initial development environment: - Developer workstation: Arch/Garuda
Linux. - Linux target: Arch/Garuda first. - Windows target: Windows
10/11. - Android target: physical Android device and emulator where
available. - GitHub Actions for builds that require Windows runners. -
Avoid making Docker a mandatory development dependency. - Keep local
setup reproducible through documented native toolchains.

Suggested initial tools: - Rust stable toolchain. - Cargo workspace. -
Qt 6 and Qt Creator or preferred QML editor. - Android Studio and
Kotlin/Gradle. - Visual Studio on Windows for WinUI 3 development. -
Protobuf compiler/code generation. - Wireshark for network debugging. -
SQLite inspection tools. - GitHub Actions.

------------------------------------------------------------------------

## 17. Risks and mitigations

  -----------------------------------------------------------------------
  Risk                    Impact                  Mitigation
  ----------------------- ----------------------- -----------------------
  Android background      Persistent connectivity Reconnect, user-visible
  limits                  may be interrupted      foreground modes,
                                                  deferred work

  NAT traversal           Remote connections fail LAN-first development,
  complexity              on some networks        relay fallback

  Cross-platform UI       Feature parity becomes  Native UI with shared
  complexity              expensive               design system and
                                                  protocol

  Rust FFI complexity     Integration bugs        Keep FFI surface small;
                                                  use IPC where practical

  Permission differences  Same action unavailable Capability discovery
                          on all OSes             and platform-specific
                                                  support

  Scope expansion         MVP never ships         Strict release gates
                                                  and feature priorities

  Security                Remote compromise       Threat modeling, least
  vulnerabilities                                 privilege, independent
                                                  review

  Protocol evolution      Old/new nodes           Explicit versions and
                          incompatible            compatibility tests

  Battery drain           Poor Android experience Event-driven design,
                                                  measured background
                                                  work

  Workflow failures       Unpredictable           Durable run state,
                          cross-device execution  timeouts, idempotency,
                                                  logs
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 18. Decisions to keep open

Do not prematurely lock these choices: 1. Final public brand and domain
after availability checks. 2. Qt 6 licensing and distribution strategy.
3. Exact minimum Android SDK after testing required APIs. 4. Whether
Windows agent is Rust-hosted or C#-hosted around a shared Rust library.
5. Exact NAT traversal implementation and relay provider. 6. Whether
screen streaming uses WebRTC or another media transport. 7. Whether
workflow editor uses a Qt/QML graph component or a separately embedded
graph canvas. 8. Whether optional account sync is worth operating and
maintaining.

For each decision, create an Architecture Decision Record (ADR) with
context, options, trade-offs, decision, and consequences.

------------------------------------------------------------------------

# 19. Master implementation prompt for an AI coding agent

The following prompt is intended to be copied into a coding agent after
creating the `void-synkro` repository.

## MASTER PROMPT --- BUILD VOID / SYNKRO

You are the principal software architect and senior cross-platform
systems engineer responsible for designing and implementing **SYNKRO**,
a local-first, decentralized device orchestration and automation
ecosystem under the VOID organization.

Your task is to build a production-minded application ecosystem for
Linux, Windows, and Android. Do not treat this as three unrelated
applications. Build a shared, versioned protocol and a common security
model, with native interfaces and platform-specific adapters.

### Product mission

Connect Linux, Windows, and Android devices so users can securely
discover, pair, synchronize, control selected capabilities, and create
visual cross-device automations.

The system must be: - Local-first. - Peer-to-peer by default. - Secure
by design. - Native on each platform. - Modular and extensible. -
Explicit about permissions. - Useful without cloud connectivity for LAN
features. - Resilient to disconnections and partial platform support.

### Required technology direction

-   Rust shared core.
-   Tokio asynchronous runtime.
-   Quinn for QUIC transport, subject to prototype validation.
-   rustls/TLS for authenticated encryption.
-   Protocol Buffers for protocol messages.
-   mDNS/DNS-SD for LAN discovery.
-   SQLite for local state.
-   Qt 6/QML for Linux UI.
-   C# and WinUI 3 for Windows UI.
-   Kotlin and Jetpack Compose for Android UI.
-   Native platform adapters.
-   GitHub Actions for CI.

You may recommend a change when there is a concrete technical reason.
Record major changes in ADRs. Do not introduce unnecessary frameworks or
infrastructure.

### Architecture requirements

1.  Create a Rust workspace with small crates and clear dependency
    boundaries.
2.  Define the Synkro Protocol (SKP) before implementing
    feature-specific communication.
3.  Implement unique device identity and explicit trust pairing.
4.  Separate discovery from authentication and authorization.
5.  Keep the background agent independent from the UI.
6.  Keep OS-specific APIs behind platform adapters.
7.  Ensure every target device enforces its own capability permissions.
8.  Use typed, validated operations rather than arbitrary remote command
    strings.
9.  Make LAN connectivity work without an account or cloud service.
10. Add remote signaling and relay only after LAN connectivity is
    reliable.
11. Store only necessary data locally.
12. Use migrations and versioned schemas.
13. Design all operations for timeouts, cancellation, errors, and
    reconnects.
14. Keep protocol and workflow schemas backward-compatible where
    practical.

### Security requirements

-   Use established cryptographic libraries and protocols; never
    implement custom cryptography.
-   Keep private keys on their device.
-   Use platform-protected key storage.
-   Require explicit pairing approval.
-   Verify device identities.
-   Use capability-based authorization.
-   Default sensitive features to off.
-   Prevent replay and duplicate execution.
-   Validate file paths and workflow definitions.
-   Do not expose unrestricted shell access.
-   Do not bypass operating-system security or consent prompts.
-   Maintain audit logs for sensitive operations.
-   Support device revocation.
-   Never log secrets, private keys, clipboard contents, or file
    contents.

### Engineering rules

-   Inspect the repository before making changes.
-   Do not overwrite existing work without understanding it.
-   Write a short implementation plan before substantial changes.
-   Implement in small, testable increments.
-   Compile and test after each meaningful change.
-   Use idiomatic Rust, Kotlin, C#, and QML.
-   Avoid giant source files and monolithic modules.
-   Avoid placeholder implementations that are presented as working
    features.
-   Do not fake network success, transfer completion, pairing, or
    automation results.
-   Clearly label unsupported platform features.
-   Keep documentation synchronized with actual behavior.
-   Add tests for success, failure, permissions, interruption, and
    malformed input.
-   Never silently weaken security to make a demo work.
-   Do not add Docker as a required development dependency.

### Implementation order

**Stage 0 --- Repository and architecture** - Inspect repository. -
Create workspace and module skeleton. - Add README, CONTRIBUTING,
SECURITY, architecture docs, and ADR template. - Set up formatting,
linting, tests, and CI. - Document build prerequisites for all
platforms.

**Stage 1 --- Protocol** - Define message envelope. - Define device
handshake. - Define protocol version negotiation. - Define pairing
messages. - Define status and error messages. - Generate language
bindings where needed. - Add compatibility tests.

**Stage 2 --- Identity and trust** - Generate device ID and identity
keys. - Implement protected key-storage interfaces. - Implement pairing
challenge and verification. - Store trusted peers and capabilities. -
Implement revocation. - Add security tests.

**Stage 3 --- LAN networking** - Implement mDNS discovery. - Implement
authenticated QUIC connections. - Implement heartbeat and connection
state. - Implement reconnect with bounded backoff. - Implement
structured diagnostics. - Prove communication between two nodes before
adding feature complexity.

**Stage 4 --- Three platform nodes** - Linux Rust daemon and Qt/QML
dashboard. - Windows agent and WinUI 3 dashboard. - Android Kotlin
application and lifecycle-aware node. - Display paired devices and
accurate status. - Test all three pair combinations.

**Stage 5 --- File transfer** - Transfer request and approval. - Chunked
streaming. - Progress. - Integrity verification. - Safe destination
handling. - Resume support. - Transfer history.

**Stage 6 --- Clipboard and notifications** - Explicit opt-in. -
Per-device policy. - Origin IDs and loop prevention. - Platform
adapters. - Clear handling of denied permissions.

**Stage 7 --- Authorized control** - Typed action registry. - Capability
authorization. - Application launch. - Lock and power actions where
supported. - Confirmation for sensitive operations. - Audit history.

**Stage 8 --- Synkro Flow** - Versioned workflow schema. - Graph
validation. - Trigger, condition and action registries. - Distributed
execution. - Idempotency and retries. - Visual editor. - Execution
history. - Import/export.

**Stage 9 --- Remote connectivity** - Signaling. - Connectivity
negotiation. - NAT traversal. - Relay fallback. - Rate limiting. -
Remote connection diagnostics. - Verify relay cannot read protected
application payloads.

**Stage 10 --- Release** - Signed builds. - Installation and upgrade
tests. - Compatibility matrix. - Security review. - Performance and
battery profiling. - User documentation. - Release checklist.

### Required response format when working on the repository

Before each implementation phase, report: 1. What exists already. 2.
What is missing. 3. The proposed files/modules to change. 4. Security
and compatibility implications. 5. The tests that will prove completion.

After implementation, report: 1. Files created or changed. 2. Actual
functionality implemented. 3. Commands executed. 4. Test/build results.
5. Known limitations. 6. Next smallest logical step.

Do not claim completion unless the implementation and relevant tests
demonstrate it.

### First task

Start with **Stage 0 only**.

Inspect the repository and existing files. If it is empty, initialize
the monorepo and Rust workspace. Create the architecture documentation,
ADR template, development setup guide, security policy, and CI skeleton.

Do not attempt to implement all platforms or all features in one pass.
Finish Stage 0 with a clean, buildable repository foundation and a clear
report. Then wait for approval before moving to Stage 1.

------------------------------------------------------------------------

## 20. Definition of done for SYNKRO 1.0

SYNKRO 1.0 is ready only when:

-   Linux, Windows, and Android have usable native applications.
-   Nodes can discover and securely pair.
-   Device revocation works.
-   LAN communication works without cloud.
-   File transfer is reliable and resumable.
-   Clipboard synchronization is consent-based and loop-safe.
-   Notifications work only with the required permissions.
-   Remote actions are typed, authorized, and audited.
-   Visual workflows can be created, validated, executed, and inspected.
-   Remote connectivity has a secure relay fallback.
-   Unsupported platform capabilities are clearly disclosed.
-   Signed installation and update paths exist.
-   Cross-platform integration tests pass.
-   Security review findings are resolved or explicitly documented.
-   Privacy controls and data deletion are understandable.

------------------------------------------------------------------------

## 21. Final product direction

SYNKRO should become a developer-grade device ecosystem rather than a
collection of convenience features.

The differentiator is the combination of: - Native integration across
three operating systems. - A decentralized device mesh. - A shared,
versioned protocol. - Target-enforced capability security. - A visual
distributed automation engine. - Local-first operation with optional
remote connectivity.

**Build the mesh first. Build capabilities on top of it. Build
automation last.**

**VOID / SYNKRO --- Your devices. Your network. Your rules.**
