import { AlertTriangle, Bell, X } from "lucide-react";
import { AlertRecord } from "../api/netpaneApi";

interface AlertToastStackProps {
  toasts: AlertRecord[];
  onDismiss: (id: number) => void;
  onOpenAlerts: () => void;
}

export function AlertToastStack({ toasts, onDismiss, onOpenAlerts }: AlertToastStackProps) {
  if (toasts.length === 0) return null;

  return (
    <div className="toast-stack" role="status" aria-live="polite">
      {toasts.slice(0, 3).map((t) => (
        <div key={t.id} className={`alert-toast ${t.severity}`}>
          <button type="button" className="toast-body" onClick={onOpenAlerts}>
            <span className="toast-icon">
              {t.severity === "info" ? <Bell size={14} /> : <AlertTriangle size={14} />}
            </span>
            <span className="toast-text">
              <strong>{t.title}</strong>
              <small>{t.detail}</small>
            </span>
          </button>
          <button
            type="button"
            className="toast-close"
            aria-label="Dismiss alert"
            onClick={() => onDismiss(t.id)}
          >
            <X size={13} />
          </button>
        </div>
      ))}
    </div>
  );
}
