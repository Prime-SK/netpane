/// Initial SQLite WAL schema (v2) with multi-resolution time-series tables (`1s`, `1m`, `1h`)
/// tagged by active Windows network (`network_id`).
pub const SCHEMA_BASE: &str = r#"
CREATE TABLE IF NOT EXISTS schema_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS networks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    network_key TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    group_name TEXT,
    adapter_kind TEXT NOT NULL DEFAULT 'other',
    gateway_mac TEXT,
    first_seen_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO networks (id, network_key, display_name, adapter_kind, first_seen_at, last_seen_at)
VALUES (0, 'unknown', 'Unclassified / Earlier', 'other', 0, 0);

CREATE TABLE IF NOT EXISTS apps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    exe_path TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    publisher TEXT,
    sha256 TEXT,
    signature_status TEXT NOT NULL DEFAULT 'unknown',
    icon_png BLOB,
    first_seen_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS hosts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ip_addr TEXT NOT NULL,
    hostname TEXT,
    is_lan INTEGER NOT NULL DEFAULT 0,
    country_code TEXT,
    asn TEXT,
    first_seen_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    UNIQUE(ip_addr, hostname)
);

CREATE TABLE IF NOT EXISTS traffic_1s (
    bucket_ts INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    protocol TEXT NOT NULL,
    is_lan INTEGER NOT NULL DEFAULT 0,
    network_id INTEGER NOT NULL DEFAULT 0 REFERENCES networks(id) ON DELETE SET DEFAULT,
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket_ts, app_id, host_id, protocol, is_lan, network_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_traffic_1s_ts ON traffic_1s(bucket_ts);
CREATE INDEX IF NOT EXISTS idx_traffic_1s_net_ts ON traffic_1s(network_id, bucket_ts);

CREATE TABLE IF NOT EXISTS traffic_1m (
    bucket_ts INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    protocol TEXT NOT NULL,
    is_lan INTEGER NOT NULL DEFAULT 0,
    network_id INTEGER NOT NULL DEFAULT 0 REFERENCES networks(id) ON DELETE SET DEFAULT,
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket_ts, app_id, host_id, protocol, is_lan, network_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_traffic_1m_ts ON traffic_1m(bucket_ts);
CREATE INDEX IF NOT EXISTS idx_traffic_1m_net_ts ON traffic_1m(network_id, bucket_ts);

CREATE TABLE IF NOT EXISTS traffic_1h (
    bucket_ts INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    protocol TEXT NOT NULL,
    is_lan INTEGER NOT NULL DEFAULT 0,
    network_id INTEGER NOT NULL DEFAULT 0 REFERENCES networks(id) ON DELETE SET DEFAULT,
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket_ts, app_id, host_id, protocol, is_lan, network_id)
) WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS idx_traffic_1h_ts ON traffic_1h(bucket_ts);
CREATE INDEX IF NOT EXISTS idx_traffic_1h_net_ts ON traffic_1h(network_id, bucket_ts);

CREATE TABLE IF NOT EXISTS firewall_profiles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    mode TEXT NOT NULL DEFAULT 'click_to_block',
    is_active INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS firewall_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id INTEGER NOT NULL REFERENCES firewall_profiles(id) ON DELETE CASCADE,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    action TEXT NOT NULL,
    direction TEXT NOT NULL DEFAULT 'both',
    created_at INTEGER NOT NULL,
    UNIQUE(profile_id, app_id, direction)
);

CREATE TABLE IF NOT EXISTS alerts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at INTEGER NOT NULL,
    severity TEXT NOT NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT NOT NULL,
    app_id INTEGER REFERENCES apps(id) ON DELETE SET NULL,
    host_id INTEGER REFERENCES hosts(id) ON DELETE SET NULL,
    is_read INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_alerts_created ON alerts(created_at DESC);

CREATE TABLE IF NOT EXISTS lan_devices (
    mac_addr TEXT PRIMARY KEY,
    ip_addr TEXT NOT NULL,
    hostname TEXT,
    vendor TEXT,
    custom_name TEXT,
    device_kind TEXT,
    first_seen_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    is_online INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS usage_quotas (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    limit_bytes INTEGER NOT NULL,
    period TEXT NOT NULL,
    reset_day INTEGER NOT NULL DEFAULT 1,
    warn_percent INTEGER NOT NULL DEFAULT 80,
    enabled INTEGER NOT NULL DEFAULT 1
);

INSERT OR IGNORE INTO firewall_profiles (name, mode, is_active) VALUES
    ('Home', 'click_to_block', 1),
    ('Public Wi-Fi', 'ask_to_connect', 0),
    ('Work', 'click_to_block', 0);

INSERT OR IGNORE INTO schema_meta (key, value) VALUES ('schema_version', '2');
"#;

/// Idempotent zero-data-loss migration for existing v1 `netpane.db` files created before
/// per-network tracking (`network_id`) existed.
pub const MIGRATE_V1_TO_V2: &str = r#"
CREATE TABLE IF NOT EXISTS networks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    network_key TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    group_name TEXT,
    adapter_kind TEXT NOT NULL DEFAULT 'other',
    gateway_mac TEXT,
    first_seen_at INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO networks (id, network_key, display_name, adapter_kind, first_seen_at, last_seen_at)
VALUES (0, 'unknown', 'Unclassified / Earlier', 'other', 0, 0);

ALTER TABLE traffic_1s RENAME TO traffic_1s_v1;
CREATE TABLE traffic_1s (
    bucket_ts INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    protocol TEXT NOT NULL,
    is_lan INTEGER NOT NULL DEFAULT 0,
    network_id INTEGER NOT NULL DEFAULT 0 REFERENCES networks(id) ON DELETE SET DEFAULT,
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket_ts, app_id, host_id, protocol, is_lan, network_id)
) WITHOUT ROWID;
INSERT INTO traffic_1s (bucket_ts, app_id, host_id, protocol, is_lan, network_id, bytes_in, bytes_out)
SELECT bucket_ts, app_id, host_id, protocol, is_lan, 0, bytes_in, bytes_out FROM traffic_1s_v1;
DROP TABLE traffic_1s_v1;
CREATE INDEX IF NOT EXISTS idx_traffic_1s_ts ON traffic_1s(bucket_ts);
CREATE INDEX IF NOT EXISTS idx_traffic_1s_net_ts ON traffic_1s(network_id, bucket_ts);

ALTER TABLE traffic_1m RENAME TO traffic_1m_v1;
CREATE TABLE traffic_1m (
    bucket_ts INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    protocol TEXT NOT NULL,
    is_lan INTEGER NOT NULL DEFAULT 0,
    network_id INTEGER NOT NULL DEFAULT 0 REFERENCES networks(id) ON DELETE SET DEFAULT,
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket_ts, app_id, host_id, protocol, is_lan, network_id)
) WITHOUT ROWID;
INSERT INTO traffic_1m (bucket_ts, app_id, host_id, protocol, is_lan, network_id, bytes_in, bytes_out)
SELECT bucket_ts, app_id, host_id, protocol, is_lan, 0, bytes_in, bytes_out FROM traffic_1m_v1;
DROP TABLE traffic_1m_v1;
CREATE INDEX IF NOT EXISTS idx_traffic_1m_ts ON traffic_1m(bucket_ts);
CREATE INDEX IF NOT EXISTS idx_traffic_1m_net_ts ON traffic_1m(network_id, bucket_ts);

ALTER TABLE traffic_1h RENAME TO traffic_1h_v1;
CREATE TABLE traffic_1h (
    bucket_ts INTEGER NOT NULL,
    app_id INTEGER NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
    host_id INTEGER NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    protocol TEXT NOT NULL,
    is_lan INTEGER NOT NULL DEFAULT 0,
    network_id INTEGER NOT NULL DEFAULT 0 REFERENCES networks(id) ON DELETE SET DEFAULT,
    bytes_in INTEGER NOT NULL DEFAULT 0,
    bytes_out INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (bucket_ts, app_id, host_id, protocol, is_lan, network_id)
) WITHOUT ROWID;
INSERT INTO traffic_1h (bucket_ts, app_id, host_id, protocol, is_lan, network_id, bytes_in, bytes_out)
SELECT bucket_ts, app_id, host_id, protocol, is_lan, 0, bytes_in, bytes_out FROM traffic_1h_v1;
DROP TABLE traffic_1h_v1;
CREATE INDEX IF NOT EXISTS idx_traffic_1h_ts ON traffic_1h(bucket_ts);
CREATE INDEX IF NOT EXISTS idx_traffic_1h_net_ts ON traffic_1h(network_id, bucket_ts);

INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('schema_version', '2');
"#;
