import { useEffect, useState } from "react";
import {
  Check,
  Copy,
  Cpu,
  Database,
  Eye,
  EyeOff,
  Server,
  Shield,
  Sliders,
  Trash2,
  X,
} from "lucide-react";
import { DaemonStatus } from "../api/netpaneApi";
import { formatBytes } from "../data/previewData";

interface SettingsModalProps {
  daemonStatus: DaemonStatus | null;
  theme: "dark" | "light";
  minimizeToTray: boolean;
  showHardware: boolean;
  incognito: boolean;
  alertsSnoozed: boolean;
  threatGuardEnabled: boolean;
  vtApiKey: string;
  onClose: () => void;
  onToggleTheme: () => void;
  onToggleMinimizeToTray: () => void;
  onToggleShowHardware: () => void;
  onToggleIncognito: () => void;
  onToggleSnooze: () => void;
  onToggleThreatGuard: () => void;
  onSaveVtApiKey: (key: string) => void;
  onVacuumDb: () => Promise<void>;
  onClearHistory: () => Promise<void>;
}

type SettingsTab = "general" | "security" | "service";

export function SettingsModal({
  daemonStatus,
  theme,
  minimizeToTray,
  showHardware,
  incognito,
  alertsSnoozed,
  threatGuardEnabled,
  vtApiKey,
  onClose,
  onToggleTheme,
  onToggleMinimizeToTray,
  onToggleShowHardware,
  onToggleIncognito,
  onToggleSnooze,
  onToggleThreatGuard,
  onSaveVtApiKey,
  onVacuumDb,
  onClearHistory,
}: SettingsModalProps) {
  const [section, setSection] = useState<SettingsTab>("general");
  const [draftKey, setDraftKey] = useState(vtApiKey);
  const [revealKey, setRevealKey] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const [vacuuming, setVacuuming] = useState(false);
  const [copiedCmd, setCopiedCmd] = useState(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const installCmd = "netpane-daemon.exe --install-service";

  const handleSaveKey = () => {
    onSaveVtApiKey(draftKey.trim());
    setSavedNotice(true);
    window.setTimeout(() => setSavedNotice(false), 1800);
  };

  const handleVacuum = async () => {
    setVacuuming(true);
    try {
      await onVacuumDb();
    } finally {
      setVacuuming(false);
    }
  };

  const copyCommand = async () => {
    try {
      await navigator.clipboard.writeText(installCmd);
      setCopiedCmd(true);
      window.setTimeout(() => setCopiedCmd(false), 1800);
    } catch {
      // Clipboard unavailable
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={onClose}>
      <div
        className="modal-card settings-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Netpane Settings"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <h3>Netpane Settings</h3>
          <button type="button" className="toast-close" onClick={onClose} aria-label="Close">
            <X size={16} />
          </button>
        </div>

        <div className="settings-tabs">
          <button
            type="button"
            className={`pill-btn ${section === "general" ? "active" : ""}`}
            onClick={() => setSection("general")}
          >
            <span className="settings-tab-lbl">
              <Sliders size={12} />
              General
            </span>
          </button>
          <button
            type="button"
            className={`pill-btn ${section === "security" ? "active" : ""}`}
            onClick={() => setSection("security")}
          >
            <span className="settings-tab-lbl">
              <Shield size={12} />
              Security &amp; Threat Intel
            </span>
          </button>
          <button
            type="button"
            className={`pill-btn ${section === "service" ? "active" : ""}`}
            onClick={() => setSection("service")}
          >
            <span className="settings-tab-lbl">
              <Server size={12} />
              Service &amp; Database
            </span>
          </button>
        </div>

        {section === "general" && (
          <div className="settings-body">
            <div className="settings-row">
              <div>
                <strong>Appearance Theme</strong>
                <small>Switch between calm dark and crisp light themes.</small>
              </div>
              <button type="button" className="scale-badge" onClick={onToggleTheme}>
                {theme === "dark" ? "Dark" : "Light"}
              </button>
            </div>

            <div className="settings-row">
              <div>
                <strong>Close Window to System Tray</strong>
                <small>Keep monitoring silently when you click the close (X) button.</small>
              </div>
              <button
                type="button"
                className={`onoff-pill ${minimizeToTray ? "on" : "off"}`}
                onClick={onToggleMinimizeToTray}
              >
                {minimizeToTray ? "ON" : "OFF"}
              </button>
            </div>

            <div className="settings-row">
              <div>
                <strong>
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                    <Cpu size={13} />
                    Hardware Activity Strip (Graph)
                  </span>
                </strong>
                <small>Show live CPU % and RAM % in the Graph toolbar alongside spikes.</small>
              </div>
              <button
                type="button"
                className={`onoff-pill ${showHardware ? "on" : "off"}`}
                onClick={onToggleShowHardware}
              >
                {showHardware ? "ON" : "OFF"}
              </button>
            </div>

            <div className="settings-row">
              <div>
                <strong>Incognito Mode</strong>
                <small>Pause saving new traffic history and security alerts to disk.</small>
              </div>
              <button
                type="button"
                className={`onoff-pill ${incognito ? "on" : "off"}`}
                onClick={onToggleIncognito}
              >
                {incognito ? "ON" : "OFF"}
              </button>
            </div>

            <div className="settings-row">
              <div>
                <strong>Snooze Alert Popups</strong>
                <small>Keep recording alerts in the Alerts tab without showing popups.</small>
              </div>
              <button
                type="button"
                className={`onoff-pill ${alertsSnoozed ? "on" : "off"}`}
                onClick={onToggleSnooze}
              >
                {alertsSnoozed ? "ON" : "OFF"}
              </button>
            </div>
          </div>
        )}

        {section === "security" && (
          <div className="settings-body">
            <div className="settings-row">
              <div>
                <strong>Local Threat List Guard</strong>
                <small>
                  100% offline check against local threat indicators (add custom IPs or domains in{" "}
                  <code>threat-list.txt</code>).
                </small>
              </div>
              <button
                type="button"
                className={`onoff-pill ${threatGuardEnabled ? "on" : "off"}`}
                onClick={onToggleThreatGuard}
              >
                {threatGuardEnabled ? "ON" : "OFF"}
              </button>
            </div>

            <div className="settings-box">
              <strong>VirusTotal SHA-256 Hash Lookup (Optional, Bring Your Own Key)</strong>
              <p className="settings-hint">
                Stored only on this PC. Netpane never contacts VirusTotal automatically and never
                uploads executables — it checks only a file&apos;s SHA-256 hash when you manually
                click <em>Check SHA-256 on VirusTotal</em> in the Firewall tab.
              </p>
              <div className="settings-key-row">
                <input
                  type={revealKey ? "text" : "password"}
                  placeholder="Paste your free VirusTotal v3 API key..."
                  value={draftKey}
                  onChange={(e) => setDraftKey(e.target.value)}
                />
                <button
                  type="button"
                  className="net-save-btn"
                  title={revealKey ? "Hide key" : "Show key"}
                  onClick={() => setRevealKey((v) => !v)}
                >
                  {revealKey ? <EyeOff size={13} /> : <Eye size={13} />}
                </button>
                <button type="button" className="primary-btn" onClick={handleSaveKey}>
                  {savedNotice ? "Saved" : "Save"}
                </button>
              </div>
            </div>
          </div>
        )}

        {section === "service" && (
          <div className="settings-body">
            <div className="settings-status-grid">
              <div className="settings-stat-card">
                <span className="settings-stat-lbl">Capture Engine</span>
                <strong>
                  {daemonStatus?.capture_mode === "elevated_etw"
                    ? "Live Windows ETW"
                    : "Standard IP Helper"}
                </strong>
              </div>
              <div className="settings-stat-card">
                <span className="settings-stat-lbl">WFP Firewall</span>
                <strong>
                  {daemonStatus?.wfp_enforced ? "Active (Kernel Enforced)" : "Rules Saved (Needs Admin)"}
                </strong>
              </div>
              <div className="settings-stat-card">
                <span className="settings-stat-lbl">Background Mode</span>
                <strong>
                  {daemonStatus?.running_as_service
                    ? "Windows Service (Auto)"
                    : daemonStatus?.connected_via_pipe
                      ? "Elevated Daemon (Pipe)"
                      : "Embedded Local Engine"}
                </strong>
              </div>
              <div className="settings-stat-card">
                <span className="settings-stat-lbl">SQLite Database Size</span>
                <strong className="tabular">
                  {daemonStatus ? formatBytes(daemonStatus.db_size_bytes) : "—"}
                </strong>
              </div>
            </div>

            <div className="settings-box">
              <strong>Run Automatically on Boot (Zero Terminal Windows)</strong>
              <p className="settings-hint">
                Install <code>NetpaneService</code> once from an Administrator terminal (or via the
                Windows installer) so Netpane tracks traffic and enforces WFP firewall rules 24/7.
              </p>
              <div className="settings-cmd-row">
                <code>{installCmd}</code>
                <button
                  type="button"
                  className="net-save-btn"
                  title="Copy command"
                  onClick={() => void copyCommand()}
                >
                  {copiedCmd ? <Check size={13} /> : <Copy size={13} />}
                </button>
              </div>
            </div>

            <div className="settings-row">
              <div>
                <strong>Database Maintenance</strong>
                <small title={daemonStatus?.db_path ?? ""}>
                  {daemonStatus?.db_path ?? "Local SQLite WAL"}
                </small>
              </div>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  type="button"
                  className="scale-badge"
                  disabled={vacuuming}
                  onClick={() => void handleVacuum()}
                >
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                    <Database size={12} />
                    {vacuuming ? "Compacting..." : "Compact DB"}
                  </span>
                </button>
                <button
                  type="button"
                  className="scale-badge"
                  style={{ color: "#fca5a5", borderColor: "rgba(239, 68, 68, 0.45)" }}
                  onClick={() => void onClearHistory()}
                >
                  <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                    <Trash2 size={12} />
                    Clear History
                  </span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
