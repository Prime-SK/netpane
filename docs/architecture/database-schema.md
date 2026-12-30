# SQLite Database Schema & Rollup Strategy

Netpane stores all history locally in `%ProgramData%\Netpane\netpane.db` using SQLite **WAL mode** (`PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;`).

## Multi-Resolution Rollups (Fast Unlimited History)

To keep unlimited history fast and compact instead of bloating to gigabytes:

| Table | Resolution | Retention | Purpose |
| :--- | :--- | :--- | :--- |
| `traffic_1s` | 1 second | Rolling 24 hours | Smooth live zoom, 5-minute & 3-hour charts, click-and-drag spike inspection |
| `traffic_1m` | 1 minute | Rolling 30 days | Weekly and monthly timelines without lag |
| `traffic_1h` | 1 hour | **Unlimited (Forever)** | Multi-year historical analytics in a few dozen megabytes |

A background rollup task compacts completed minutes from `traffic_1s` -> `traffic_1m` and completed hours from `traffic_1m` -> `traffic_1h`, then prunes expired fine-grained rows cleanly without blocking live ingestion.

## Core Tables

1. `apps` — `id`, `exe_path` (unique), `display_name`, `publisher`, `sha256`, `signature_status`, `icon_png`, `first_seen_at`, `last_seen_at`
2. `hosts` — `id`, `ip_addr`, `hostname`, `is_lan`, `country_code`, `asn`, `first_seen_at`, `last_seen_at`
3. `traffic_1s` / `traffic_1m` / `traffic_1h` — `bucket_ts`, `app_id`, `host_id`, `protocol`, `is_lan`, `bytes_in`, `bytes_out`
4. `firewall_profiles` — `id`, `name`, `mode`, `is_active`
5. `firewall_rules` — `id`, `profile_id`, `app_id`, `action`, `direction`, `created_at`
6. `alerts` — `id`, `created_at`, `severity`, `kind`, `title`, `detail`, `app_id`, `host_id`, `is_read`
7. `lan_devices` — `mac_addr` (PK), `ip_addr`, `hostname`, `vendor`, `custom_name`, `device_kind`, `first_seen_at`, `last_seen_at`, `is_online`
8. `usage_quotas` — `id`, `name`, `limit_bytes`, `period`, `reset_day`, `warn_percent`, `enabled`
