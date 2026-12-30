# Daemon <-> Desktop UI IPC Protocol

## Transport

- **Windows:** Named Pipe at `\\.\pipe\netpane-daemon-v1`
- **Security:** Created by `netpane-daemon` with a restrictive Windows DACL allowing only `LOCAL SYSTEM`, local `Administrators`, and the interactive desktop user session. Zero TCP ports are opened by default.
- **Framing:** Length-prefixed binary frames (`u32` little-endian length + UTF-8 JSON during development, optional MessagePack `rmp-serde` for high-frequency streams).

## Request / Response Commands (`IpcRequest` -> `IpcResponse`)

| Request | Description |
| :--- | :--- |
| `Ping` | Health check returning daemon version, uptime, active collector mode, current network name, and incognito status |
| `QueryGraph { range, filter, network_filter }` | Returns bucketed `(timestamp, bytes_in, bytes_out)` series + top apps/hosts/protocols for the selected window & optional network |
| `QueryUsage { range, scope, direction, network_filter }` | Returns total incoming/outgoing, LAN vs. WAN totals, and ranked Apps, Hosts, and Traffic Type lists (optionally scoped to one network/group) |
| `ListNetworks` | Lists detected Wi-Fi/Ethernet/Cellular networks with their custom group names, live flag, and total recorded bytes |
| `SetNetworkGroup { network_id, group_name }` | Assigns or clears a logical group name (e.g., combining Home Wi-Fi + Home Ethernet into `"Home Network"`) |
| `ListFirewallState` | Returns tracked apps with signature status, live activity flag, profiles, and allow/block state |
| `SetAppFirewallRule { app_id, action, profile_id }` | Applies an allow/block rule via WFP and persists it in SQLite |
| `SetFirewallMode { mode }` | Switches between `ClickToBlock`, `AskToConnect` (grandfathering existing apps), and `Lockdown` |
| `ListPendingPrompts` / `ResolvePendingPrompt` | Lists and resolves interactive `AskToConnect` Allow / Allow Once / Block prompts |
| `ListAlerts { limit, unread_only }` | Returns chronological security and bandwidth alerts |
| `ListLanDevices` / `ScanLanNow` / `UpdateLanDevice` | Lists discovered local network devices, runs an active ARP sweep, and saves custom labels/icons |
| `SetThreatGuardEnabled` / `CheckVirusTotal` | Toggles local offline threat-list alerts and runs manual BYOK SHA-256 VirusTotal hash lookups |
| `VacuumDatabase` | Runs SQLite WAL checkpoint and `VACUUM` to reclaim disk space |
| `SetIncognito { enabled }` | Pauses or resumes writing new traffic history to SQLite |

## Server-Push Events (`DaemonEvent`)

- `LiveTick(TrafficTick)` — Emitted every 1 second for smooth live graph scrolling and Mini Graph updates.
- `AlertRaised(AlertEvent)` — Triggers an immediate badge update and quiet toast notification.
- `AskToConnectPrompt(PendingConnection)` — Prompts the user to Allow / Block / Allow Once a newly seen app.
