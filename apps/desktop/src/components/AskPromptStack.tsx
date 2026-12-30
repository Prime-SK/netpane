import { AppWindow, Check, Clock, ShieldAlert, ShieldCheck, ShieldQuestion, X } from "lucide-react";
import { AskDecision, PendingConnectionPrompt } from "../api/netpaneApi";

interface AskPromptStackProps {
  prompts: PendingConnectionPrompt[];
  onResolve: (promptId: string, decision: AskDecision) => void;
}

export function AskPromptStack({ prompts, onResolve }: AskPromptStackProps) {
  if (prompts.length === 0) return null;

  return (
    <div className="ask-prompt-stack" role="dialog" aria-label="Ask to Connect prompts">
      {prompts.slice(0, 3).map((p) => (
        <div key={p.prompt_id} className="ask-card">
          <div className="ask-card-head">
            <span className="ask-card-badge">
              <ShieldQuestion size={13} />
              Ask to Connect
            </span>
            {p.signature_status === "verified" ? (
              <span className="ask-sig verified" title={p.publisher ?? "Verified Publisher"}>
                <ShieldCheck size={12} />
                Verified
              </span>
            ) : (
              <span className="ask-sig unsigned" title="No verified Authenticode signature">
                <ShieldAlert size={12} />
                Unsigned
              </span>
            )}
          </div>

          <div className="ask-app-row">
            {p.icon_data_url ? (
              <img src={p.icon_data_url} alt="" className="ask-app-ico" />
            ) : (
              <span className="ask-app-ico-box">
                <AppWindow size={16} />
              </span>
            )}
            <div className="ask-app-copy">
              <strong className="ask-app-name">{p.display_name}</strong>
              <span className="ask-app-host">
                wants to connect to <code>{p.remote_host}</code>
              </span>
              <span className="ask-app-path" title={p.exe_path}>
                {p.exe_path}
              </span>
            </div>
          </div>

          <div className="ask-actions">
            <button
              type="button"
              className="ask-btn allow"
              onClick={() => onResolve(p.prompt_id, "allow")}
            >
              <Check size={13} />
              Allow
            </button>
            <button
              type="button"
              className="ask-btn once"
              title="Permit until Netpane restarts"
              onClick={() => onResolve(p.prompt_id, "allow_once")}
            >
              <Clock size={12} />
              Once
            </button>
            <button
              type="button"
              className="ask-btn block"
              onClick={() => onResolve(p.prompt_id, "block")}
            >
              <X size={13} />
              Block
            </button>
          </div>
        </div>
      ))}
    </div>
  );
}
