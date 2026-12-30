import { useEffect, useId, useMemo, useRef, useState } from "react";
import {
  Cable,
  Check,
  ChevronDown,
  Globe,
  Layers,
  Network,
  RotateCcw,
  SlidersHorizontal,
  Smartphone,
  Wifi,
} from "lucide-react";
import { NetworkAdapterKind, NetworkRecord } from "../api/netpaneApi";
import { formatBytes } from "../data/previewData";

interface NetworkPickerProps {
  networks: NetworkRecord[];
  selectedNetwork: string | null;
  currentNetworkName: string | null;
  onSelectNetwork: (effectiveName: string | null) => void;
  onSetNetworkGroup: (networkId: number, groupName: string | null) => Promise<void>;
}

interface GroupedNetworkOption {
  effectiveName: string;
  members: NetworkRecord[];
  totalBytes: number;
  isCurrent: boolean;
  adapterKind: NetworkAdapterKind;
}

function adapterIcon(kind: NetworkAdapterKind, size = 13) {
  if (kind === "wifi") return <Wifi size={size} />;
  if (kind === "ethernet") return <Cable size={size} />;
  if (kind === "cellular") return <Smartphone size={size} />;
  return <Network size={size} />;
}

function adapterLabel(kind: NetworkAdapterKind): string {
  if (kind === "wifi") return "Wi-Fi";
  if (kind === "ethernet") return "Ethernet";
  if (kind === "cellular") return "Mobile";
  return "Network";
}

export function NetworkPicker({
  networks,
  selectedNetwork,
  currentNetworkName,
  onSelectNetwork,
  onSetNetworkGroup,
}: NetworkPickerProps) {
  const [open, setOpen] = useState(false);
  const [managing, setManaging] = useState(false);
  const [drafts, setDrafts] = useState<Record<number, string>>({});
  const [savingId, setSavingId] = useState<number | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const datalistId = useId();

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const groupedOptions = useMemo<GroupedNetworkOption[]>(() => {
    const byName = new Map<string, GroupedNetworkOption>();
    for (const net of networks) {
      const existing = byName.get(net.effective_name);
      if (existing) {
        existing.members.push(net);
        existing.totalBytes += net.total_bytes;
        if (net.is_current) existing.isCurrent = true;
      } else {
        byName.set(net.effective_name, {
          effectiveName: net.effective_name,
          members: [net],
          totalBytes: net.total_bytes,
          isCurrent: net.is_current,
          adapterKind: net.adapter_kind,
        });
      }
    }
    return Array.from(byName.values()).sort((a, b) => {
      if (a.isCurrent !== b.isCurrent) return a.isCurrent ? -1 : 1;
      return b.totalBytes - a.totalBytes;
    });
  }, [networks]);

  const totalAllBytes = useMemo(
    () => networks.reduce((sum, n) => sum + n.total_bytes, 0),
    [networks],
  );

  const existingGroupNames = useMemo(() => {
    const names = new Set<string>();
    for (const n of networks) {
      if (n.group_name && n.group_name.trim()) names.add(n.group_name.trim());
      names.add(n.display_name);
    }
    return Array.from(names);
  }, [networks]);

  const selectedOption = groupedOptions.find((g) => g.effectiveName === selectedNetwork) ?? null;

  const openManager = () => {
    const initial: Record<number, string> = {};
    for (const net of networks) {
      initial[net.id] = net.group_name ?? "";
    }
    setDrafts(initial);
    setManaging(true);
  };

  const handleSaveGroup = async (net: NetworkRecord, nextValue: string | null) => {
    const trimmed = nextValue?.trim() ?? "";
    const normalized = trimmed.length > 0 ? trimmed : null;
    setSavingId(net.id);
    try {
      const oldEffective = net.effective_name;
      await onSetNetworkGroup(net.id, normalized);
      setDrafts((prev) => ({ ...prev, [net.id]: normalized ?? "" }));
      if (selectedNetwork === oldEffective) {
        onSelectNetwork(normalized ?? net.display_name);
      }
    } finally {
      setSavingId(null);
    }
  };

  return (
    <div ref={rootRef} className="net-picker">
      <button
        type="button"
        className={`net-picker-trigger ${selectedNetwork !== null ? "is-filtered" : ""}`}
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        aria-haspopup="listbox"
        title={
          selectedNetwork
            ? `Showing traffic only for ${selectedNetwork}`
            : currentNetworkName
              ? `Showing all networks (Connected: ${currentNetworkName})`
              : "Filter traffic by network"
        }
      >
        <span className="net-picker-ico">
          {selectedOption ? (
            selectedOption.members.length > 1 ? (
              <Layers size={13} />
            ) : (
              adapterIcon(selectedOption.adapterKind, 13)
            )
          ) : (
            <Globe size={13} />
          )}
        </span>
        <span className="net-picker-label">{selectedNetwork ?? "All Networks"}</span>
        {selectedOption?.isCurrent && <span className="net-live-dot" title="Currently connected" />}
        <ChevronDown size={12} className="net-picker-caret" />
      </button>

      {open && (
        <div className="net-picker-popover">
          {!managing ? (
            <>
              <div className="net-popover-header">
                <span>Filter by Network</span>
                {networks.length > 0 && (
                  <button
                    type="button"
                    className="net-manage-link"
                    onClick={openManager}
                    title="Combine Wi-Fi and Ethernet under one network name"
                  >
                    <SlidersHorizontal size={11} />
                    Group / Rename
                  </button>
                )}
              </div>

              <div className="net-option-list subtle-scroll" role="listbox">
                <button
                  type="button"
                  role="option"
                  aria-selected={selectedNetwork === null}
                  className={`net-option-row ${selectedNetwork === null ? "active" : ""}`}
                  onClick={() => {
                    onSelectNetwork(null);
                    setOpen(false);
                  }}
                >
                  <span className="net-opt-check">
                    {selectedNetwork === null && <Check size={13} />}
                  </span>
                  <span className="net-opt-icon">
                    <Globe size={13} />
                  </span>
                  <span className="net-opt-copy">
                    <span className="net-opt-name">All Networks</span>
                    <span className="net-opt-sub">
                      {currentNetworkName
                        ? `Connected: ${currentNetworkName}`
                        : "Combined across all connections"}
                    </span>
                  </span>
                  <span className="net-opt-bytes tabular">{formatBytes(totalAllBytes)}</span>
                </button>

                {groupedOptions.map((opt) => {
                  const isActive = selectedNetwork === opt.effectiveName;
                  const subText =
                    opt.members.length > 1
                      ? opt.members
                          .map((m) => `${m.display_name} (${adapterLabel(m.adapter_kind)})`)
                          .join(" + ")
                      : adapterLabel(opt.adapterKind);

                  return (
                    <button
                      key={opt.effectiveName}
                      type="button"
                      role="option"
                      aria-selected={isActive}
                      className={`net-option-row ${isActive ? "active" : ""}`}
                      onClick={() => {
                        onSelectNetwork(opt.effectiveName);
                        setOpen(false);
                      }}
                    >
                      <span className="net-opt-check">{isActive && <Check size={13} />}</span>
                      <span className="net-opt-icon">
                        {opt.members.length > 1 ? (
                          <Layers size={13} />
                        ) : (
                          adapterIcon(opt.adapterKind, 13)
                        )}
                      </span>
                      <span className="net-opt-copy">
                        <span className="net-opt-name-row">
                          <span className="net-opt-name">{opt.effectiveName}</span>
                          {opt.isCurrent && <span className="net-active-tag">Live</span>}
                        </span>
                        <span className="net-opt-sub" title={subText}>
                          {subText}
                        </span>
                      </span>
                      <span className="net-opt-bytes tabular">{formatBytes(opt.totalBytes)}</span>
                    </button>
                  );
                })}

                {groupedOptions.length === 0 && (
                  <div className="net-empty-note">
                    Networks appear here automatically as soon as traffic is recorded.
                  </div>
                )}
              </div>
            </>
          ) : (
            <div className="net-manager-panel">
              <div className="net-popover-header">
                <span>Group &amp; Rename Networks</span>
                <button
                  type="button"
                  className="net-manage-link"
                  onClick={() => setManaging(false)}
                >
                  Done
                </button>
              </div>
              <p className="net-manager-hint">
                Give your Wi-Fi and Ethernet cable the same group name (for example{" "}
                <strong>Home Network</strong>) to view their combined usage together.
              </p>

              <datalist id={datalistId}>
                {existingGroupNames.map((name) => (
                  <option key={name} value={name} />
                ))}
              </datalist>

              <div className="net-manager-list subtle-scroll">
                {networks.map((net) => {
                  const currentDraft = drafts[net.id] ?? net.group_name ?? "";
                  const unchanged =
                    (currentDraft.trim() || null) === (net.group_name?.trim() || null);
                  return (
                    <div key={net.id} className="net-manager-item">
                      <div className="net-manager-meta">
                        <span className="net-opt-icon">{adapterIcon(net.adapter_kind, 12)}</span>
                        <span className="net-manager-orig" title={net.display_name}>
                          {net.display_name}
                        </span>
                        <span className="net-adapter-pill">{adapterLabel(net.adapter_kind)}</span>
                        {net.is_current && <span className="net-active-tag">Live</span>}
                      </div>
                      <div className="net-manager-input-row">
                        <input
                          type="text"
                          list={datalistId}
                          placeholder="Group name (e.g. Home Network)"
                          value={currentDraft}
                          onChange={(e) =>
                            setDrafts((prev) => ({ ...prev, [net.id]: e.target.value }))
                          }
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              void handleSaveGroup(net, currentDraft);
                            }
                          }}
                        />
                        <button
                          type="button"
                          className="net-save-btn"
                          disabled={unchanged || savingId === net.id}
                          title="Save group name"
                          onClick={() => void handleSaveGroup(net, currentDraft)}
                        >
                          <Check size={13} />
                        </button>
                        {net.group_name && (
                          <button
                            type="button"
                            className="net-reset-btn"
                            disabled={savingId === net.id}
                            title="Reset to original Windows name"
                            onClick={() => void handleSaveGroup(net, null)}
                          >
                            <RotateCcw size={12} />
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
