import { useEffect, useState } from "react";
import {
  Activity,
  BellOff,
  Check,
  Copy,
  Cpu,
  Database,
  Eye,
  EyeOff,
  HardDrive,
  KeyRound,
  Minimize2,
  Moon,
  Server,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  Sun,
  Terminal,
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
        {/* Fixed Header */}
        <div className="settings-header">
          <div className="settings-title-group">
            <img src="/netpane-mark.svg" alt="" width={18} height={18} />
            <h3>Netpane Settings</h3>
          </div>
          <button
            type="button"
            className="settings-close-btn"
            onClick={onClose}
            aria-label="Close settings"
            title="Close (Esc)"
          >
            <X size={16} />
          </button>
        </div>

        {/* Fixed Segmented Tab Bar (never jumps when switching tabs) */}
        <div className="settings-tab-track" role="tablist" aria-label="Settings categories">
          <button
            type="button"
            role="tab"
            aria-selected={section === "general"}
            className={`settings-tab-btn ${section === "general" ? "active" : ""}`}
            onClick={() => setSection("general")}
          >
            <Sliders size={14} strokeWidth={1.75} />
            <span>General</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={section === "security"}
            className={`settings-tab-btn ${section === "security" ? "active" : ""}`}
            onClick={() => setSection("security")}
          >
            <Shield size={14} strokeWidth={1.75} />
            <span>Security &amp; Threat Intel</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={section === "service"}
            className={`settings-tab-btn ${section === "service" ? "active" : ""}`}
            onClick={() => setSection("service")}
          >
            <Server size={14} strokeWidth={1.75} />
            <span>Service &amp; Database</span>
          </button>
        </div>

        {/* Fixed-height Scrollable Body — zero modal height shift across tabs */}
        <div className="settings-scroll-body subtle-scroll">
          {section === "general" && (
            <div className="settings-stack">
              <div className="settings-row">
                <div className="settings-row-lead">
                  <span className="settings-ico-tile">
                    {theme === "dark" ? (
                      <Moon size={16} strokeWidth={1.6} />
                    ) : (
                      <Sun size={16} strokeWidth={1.6} />
                    )}
                  </span>
                  <div className="settings-row-copy">
                    <strong>Appearance Theme</strong>
                    <small>Switch between calm dark and crisp light surfaces</small>
                  </div>
                </div>
                <div className="settings-mini-seg" role="radiogroup" aria-label="Theme">
                  <button
                    type="button"
                    role="radio"
                    aria-checked={theme === "dark"}
                    className={theme === "dark" ? "active" : ""}
                    onClick={() => {
                      if (theme !== "dark") onToggleTheme();
                    }}
                  >
                    <Moon size={12} />
                    <span>Dark</span>
                  </button>
                  <button
                    type="button"
                    role="radio"
                    aria-checked={theme === "light"}
                    className={theme === "light" ? "active" : ""}
                    onClick={() => {
                      if (theme !== "light") onToggleTheme();
                    }}
                  >
                    <Sun size={12} />
                    <span>Light</span>
                  </button>
                </div>
              </div>

              <div className="settings-row">
                <div className="settings-row-lead">
                  <span className="settings-ico-tile">
                    <Minimize2 size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Close Window to System Tray</strong>
                    <small>Keep monitoring silently when you click the close button</small>
                  </div>
                </div>
                <button
                  type="button"
                  className={`onoff-pill fixed-toggle ${minimizeToTray ? "on" : "off"}`}
                  onClick={onToggleMinimizeToTray}
                >
                  {minimizeToTray ? "ON" : "OFF"}
                </button>
              </div>

              <div className="settings-row">
                <div className="settings-row-lead">
                  <span className="settings-ico-tile">
                    <Cpu size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Hardware Activity Strip</strong>
                    <small>Show live CPU % and RAM % in the Graph toolbar alongside spikes</small>
                  </div>
                </div>
                <button
                  type="button"
                  className={`onoff-pill fixed-toggle ${showHardware ? "on" : "off"}`}
                  onClick={onToggleShowHardware}
                >
                  {showHardware ? "ON" : "OFF"}
                </button>
              </div>

              <div className="settings-row">
                <div className="settings-row-lead">
                  <span className="settings-ico-tile">
                    <EyeOff size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Incognito Mode</strong>
                    <small>Pause saving new traffic history and security alerts to disk</small>
                  </div>
                </div>
                <button
                  type="button"
                  className={`onoff-pill fixed-toggle ${incognito ? "on" : "off"}`}
                  onClick={onToggleIncognito}
                >
                  {incognito ? "ON" : "OFF"}
                </button>
              </div>

              <div className="settings-row">
                <div className="settings-row-lead">
                  <span className="settings-ico-tile">
                    <BellOff size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Snooze Alert Popups</strong>
                    <small>Keep logging alerts quietly without showing bottom-right popups</small>
                  </div>
                </div>
                <button
                  type="button"
                  className={`onoff-pill fixed-toggle ${alertsSnoozed ? "on" : "off"}`}
                  onClick={onToggleSnooze}
                >
                  {alertsSnoozed ? "ON" : "OFF"}
                </button>
              </div>
            </div>
          )}

          {section === "security" && (
            <div className="settings-stack">
              <div className="settings-row">
                <div className="settings-row-lead">
                  <span className="settings-ico-tile">
                    <ShieldAlert size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Local Threat List Guard</strong>
                    <small>
                      100% offline check against local threat indicators (customize via{" "}
                      <code>threat-list.txt</code>)
                    </small>
                  </div>
                </div>
                <button
                  type="button"
                  className={`onoff-pill fixed-toggle ${threatGuardEnabled ? "on" : "off"}`}
                  onClick={onToggleThreatGuard}
                >
                  {threatGuardEnabled ? "ON" : "OFF"}
                </button>
              </div>

              <div className="settings-card">
                <div className="settings-card-head">
                  <span className="settings-ico-tile">
                    <KeyRound size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>VirusTotal SHA-256 Hash Lookup</strong>
                    <small>Optional, bring your own free v3 API key</small>
                  </div>
                </div>
                <p className="settings-hint">
                  Stored only on this PC. Netpane never contacts VirusTotal automatically and never
                  uploads executables — it checks only a file&apos;s SHA-256 hash when you manually
                  click Check SHA-256 on VirusTotal in the Firewall tab.
                </p>
                <div className="settings-key-row">
                  <input
                    type={revealKey ? "text" : "password"}
                    placeholder="Paste your personal VirusTotal v3 API key"
                    value={draftKey}
                    onChange={(e) => setDraftKey(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") handleSaveKey();
                    }}
                  />
                  <button
                    type="button"
                    className="settings-icon-btn"
                    title={revealKey ? "Hide API key" : "Show API key"}
                    aria-label={revealKey ? "Hide API key" : "Show API key"}
                    onClick={() => setRevealKey((v) => !v)}
                  >
                    {revealKey ? <EyeOff size={14} /> : <Eye size={14} />}
                  </button>
                  <button
                    type="button"
                    className="primary-btn settings-save-btn"
                    onClick={handleSaveKey}
                  >
                    {savedNotice ? (
                      <>
                        <Check size={13} />
                        <span>Saved</span>
                      </>
                    ) : (
                      <span>Save</span>
                    )}
                  </button>
                </div>
              </div>
            </div>
          )}

          {section === "service" && (
            <div className="settings-stack">
              <div className="settings-status-grid">
                <div className="settings-stat-card">
                  <span className="settings-ico-tile sm">
                    <Activity size={15} strokeWidth={1.6} />
                  </span>
                  <div className="settings-stat-copy">
                    <span className="settings-stat-lbl">Capture Engine</span>
                    <strong>
                      <span
                        className={`settings-live-dot ${daemonStatus?.capture_mode === "elevated_etw" ? "ok" : "warn"}`}
                      />
                      {daemonStatus?.capture_mode === "elevated_etw"
                        ? "Live Windows ETW"
                        : "Standard IP Helper"}
                    </strong>
                  </div>
                </div>

                <div className="settings-stat-card">
                  <span className="settings-ico-tile sm">
                    <ShieldCheck size={15} strokeWidth={1.6} />
                  </span>
                  <div className="settings-stat-copy">
                    <span className="settings-stat-lbl">WFP Firewall</span>
                    <strong>
                      <span
                        className={`settings-live-dot ${daemonStatus?.wfp_enforced ? "ok" : "warn"}`}
                      />
                      {daemonStatus?.wfp_enforced ? "Kernel Enforced" : "Rules Saved (Admin)"}
                    </strong>
                  </div>
                </div>

                <div className="settings-stat-card">
                  <span className="settings-ico-tile sm">
                    <Server size={15} strokeWidth={1.6} />
                  </span>
                  <div className="settings-stat-copy">
                    <span className="settings-stat-lbl">Background Mode</span>
                    <strong>
                      {daemonStatus?.running_as_service
                        ? "Windows Service"
                        : daemonStatus?.connected_via_pipe
                          ? "Elevated Daemon"
                          : "Embedded Engine"}
                    </strong>
                  </div>
                </div>

                <div className="settings-stat-card">
                  <span className="settings-ico-tile sm">
                    <HardDrive size={15} strokeWidth={1.6} />
                  </span>
                  <div className="settings-stat-copy">
                    <span className="settings-stat-lbl">SQLite Database Size</span>
                    <strong className="tabular">
                      {daemonStatus ? formatBytes(daemonStatus.db_size_bytes) : "—"}
                    </strong>
                  </div>
                </div>
              </div>

              <div className="settings-card">
                <div className="settings-card-head">
                  <span className="settings-ico-tile">
                    <Terminal size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Run Automatically on Boot</strong>
                    <small>Install NetpaneService once for 24/7 monitoring with zero terminal windows</small>
                  </div>
                </div>
                <div className="settings-cmd-row">
                  <code>{installCmd}</code>
                  <button
                    type="button"
                    className="settings-icon-btn"
                    title={copiedCmd ? "Copied" : "Copy install command"}
                    aria-label="Copy install command"
                    onClick={() => void copyCommand()}
                  >
                    {copiedCmd ? <Check size={14} color="#4ade80" /> : <Copy size={14} />}
                  </button>
                </div>
              </div>

              <div className="settings-card">
                <div className="settings-card-head">
                  <span className="settings-ico-tile">
                    <Database size={16} strokeWidth={1.6} />
                  </span>
                  <div className="settings-row-copy">
                    <strong>Database Maintenance</strong>
                    <small className="settings-db-path" title={daemonStatus?.db_path ?? ""}>
                      {daemonStatus?.db_path ?? "Local SQLite WAL"}
                    </small>
                  </div>
                </div>
                <div className="settings-card-actions">
                  <button
                    type="button"
                    className="settings-action-btn"
                    disabled={vacuuming}
                    onClick={() => void handleVacuum()}
                  >
                    <Database size={14} strokeWidth={1.7} />
                    <span>{vacuuming ? "Compacting..." : "Compact DB"}</span>
                  </button>
                  <button
                    type="button"
                    className="settings-action-btn danger"
                    onClick={() => void onClearHistory()}
                  >
                    <Trash2 size={14} strokeWidth={1.7} />
                    <span>Clear History</span>
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
