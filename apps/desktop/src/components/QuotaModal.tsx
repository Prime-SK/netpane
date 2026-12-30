import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { QuotaPeriod, QuotaStatus, UsageQuota } from "../api/netpaneApi";
import { formatBytes } from "../data/previewData";

interface QuotaModalProps {
  status: QuotaStatus | null;
  onClose: () => void;
  onSave: (quota: UsageQuota) => void;
}

const GB = 1024 * 1024 * 1024;

export function QuotaModal({ status, onClose, onSave }: QuotaModalProps) {
  const existing = status?.quota;
  const [name, setName] = useState(existing?.name ?? "Monthly ISP Cap");
  const [limitGb, setLimitGb] = useState(
    existing ? Math.max(1, Math.round(existing.limit_bytes / GB)) : 500,
  );
  const [period, setPeriod] = useState<QuotaPeriod>(existing?.period ?? "monthly");
  const [warnPercent, setWarnPercent] = useState(existing?.warn_percent ?? 80);
  const [enabled, setEnabled] = useState(existing?.enabled ?? true);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onSave({
      id: existing?.id ?? 0,
      name: name.trim() || "Data Cap",
      limit_bytes: Math.max(1, limitGb) * GB,
      period,
      reset_day: existing?.reset_day ?? 1,
      warn_percent: Math.min(100, Math.max(10, warnPercent)),
      enabled,
    });
    onClose();
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h3>Bandwidth Data Cap & Alert</h3>
          <button type="button" className="win-btn" onClick={onClose} aria-label="Close">
            <X size={14} />
          </button>
        </div>

        {status?.quota && (
          <div className="quota-live-bar">
            <div className="usage-row-top tabular">
              <span>Current period usage</span>
              <span>
                {formatBytes(status.used_bytes)} / {formatBytes(status.quota.limit_bytes)} (
                {status.percent_used}%)
              </span>
            </div>
            <div className="usage-bar-track" style={{ height: 5 }}>
              <div
                style={{
                  width: `${Math.min(100, status.percent_used)}%`,
                  background: status.percent_used >= 90 ? "#ef4444" : "var(--accent-blue)",
                }}
              />
            </div>
          </div>
        )}

        <form onSubmit={handleSubmit} className="modal-form">
          <label>
            <span>Plan Name</span>
            <input type="text" value={name} onChange={(e) => setName(e.target.value)} />
          </label>

          <div className="modal-row-2">
            <label>
              <span>Limit (GB)</span>
              <input
                type="number"
                min={1}
                max={100000}
                value={limitGb}
                onChange={(e) => setLimitGb(Number(e.target.value))}
              />
            </label>
            <label>
              <span>Period</span>
              <select value={period} onChange={(e) => setPeriod(e.target.value as QuotaPeriod)}>
                <option value="daily">Daily</option>
                <option value="weekly">Weekly</option>
                <option value="monthly">Monthly</option>
              </select>
            </label>
          </div>

          <div className="modal-row-2">
            <label>
              <span>Warn at (%)</span>
              <input
                type="number"
                min={10}
                max={100}
                value={warnPercent}
                onChange={(e) => setWarnPercent(Number(e.target.value))}
              />
            </label>
            <label style={{ justifyContent: "flex-end" }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 8, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={enabled}
                  onChange={(e) => setEnabled(e.target.checked)}
                />
                Enable alerts
              </span>
            </label>
          </div>

          <div className="modal-actions">
            <button type="button" className="scale-badge" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="primary-btn">
              Save Cap
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
