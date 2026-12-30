import { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, ChevronLeft, ChevronRight } from "lucide-react";
import { NetworkRecord } from "../api/netpaneApi";
import { NetworkPicker } from "./NetworkPicker";

export type UsagePeriodMode = "day" | "week" | "month" | "custom";

export interface UsageDateSelection {
  mode: UsagePeriodMode;
  /** Local date anchor (midnight local time). For week, any date in that Sun–Sat week; for month, 1st of month. */
  anchor: Date;
  /** Used in custom mode: inclusive start local midnight. */
  customStart: Date;
  /** Used in custom mode: inclusive end local midnight. */
  customEnd: Date;
}

interface UsageCalendarBarProps {
  selection: UsageDateSelection;
  onChange: (next: UsageDateSelection) => void;
  networks: NetworkRecord[];
  selectedNetwork: string | null;
  currentNetworkName: string | null;
  onSelectNetwork: (effectiveName: string | null) => void;
  onSetNetworkGroup: (networkId: number, groupName: string | null) => Promise<void>;
}

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTH_NAMES = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
const MONTH_SHORT = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

export function startOfLocalDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate(), 0, 0, 0, 0);
}

export function startOfLocalWeek(d: Date): Date {
  const day = startOfLocalDay(d);
  day.setDate(day.getDate() - day.getDay()); // Sunday
  return day;
}

function endOfLocalWeek(d: Date): Date {
  const s = startOfLocalWeek(d);
  s.setDate(s.getDate() + 6);
  return s;
}

function addDays(d: Date, days: number): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + days);
}

function dayKey(d: Date): number {
  return d.getFullYear() * 10000 + (d.getMonth() + 1) * 100 + d.getDate();
}

export function createDefaultUsageSelection(): UsageDateSelection {
  const today = startOfLocalDay(new Date());
  return {
    mode: "day",
    anchor: today,
    customStart: addDays(today, -6),
    customEnd: today,
  };
}

/** Converts a UsageDateSelection into exact epoch seconds `[startTs, endTs]` in local time. */
export function resolveUsageTimeRange(sel: UsageDateSelection): {
  startTs: number;
  endTs: number;
} {
  if (sel.mode === "day") {
    const start = startOfLocalDay(sel.anchor);
    const end = new Date(start.getFullYear(), start.getMonth(), start.getDate(), 23, 59, 59, 999);
    return {
      startTs: Math.floor(start.getTime() / 1000),
      endTs: Math.floor(end.getTime() / 1000),
    };
  }
  if (sel.mode === "week") {
    const start = startOfLocalWeek(sel.anchor);
    const endDay = addDays(start, 6);
    const end = new Date(
      endDay.getFullYear(),
      endDay.getMonth(),
      endDay.getDate(),
      23,
      59,
      59,
      999,
    );
    return {
      startTs: Math.floor(start.getTime() / 1000),
      endTs: Math.floor(end.getTime() / 1000),
    };
  }
  if (sel.mode === "month") {
    const start = new Date(sel.anchor.getFullYear(), sel.anchor.getMonth(), 1, 0, 0, 0, 0);
    const end = new Date(sel.anchor.getFullYear(), sel.anchor.getMonth() + 1, 0, 23, 59, 59, 999);
    return {
      startTs: Math.floor(start.getTime() / 1000),
      endTs: Math.floor(end.getTime() / 1000),
    };
  }
  // Custom range
  const a = startOfLocalDay(sel.customStart);
  const b = startOfLocalDay(sel.customEnd);
  const lo = a.getTime() <= b.getTime() ? a : b;
  const hi = a.getTime() <= b.getTime() ? b : a;
  const end = new Date(hi.getFullYear(), hi.getMonth(), hi.getDate(), 23, 59, 59, 999);
  return {
    startTs: Math.floor(lo.getTime() / 1000),
    endTs: Math.floor(end.getTime() / 1000),
  };
}

function formatSelectionLabel(sel: UsageDateSelection, today: Date): string {
  if (sel.mode === "day") {
    const sameYear = sel.anchor.getFullYear() === today.getFullYear();
    return sameYear
      ? `${MONTH_NAMES[sel.anchor.getMonth()]} ${sel.anchor.getDate()}`
      : `${MONTH_NAMES[sel.anchor.getMonth()]} ${sel.anchor.getDate()}, ${sel.anchor.getFullYear()}`;
  }
  if (sel.mode === "week") {
    const s = startOfLocalWeek(sel.anchor);
    const e = endOfLocalWeek(sel.anchor);
    return `${MONTH_SHORT[s.getMonth()]} ${s.getDate()}, ${s.getFullYear()} - ${MONTH_SHORT[e.getMonth()]} ${e.getDate()}, ${e.getFullYear()}`;
  }
  if (sel.mode === "month") {
    return `${MONTH_NAMES[sel.anchor.getMonth()]} ${sel.anchor.getFullYear()}`;
  }
  const a = startOfLocalDay(sel.customStart);
  const b = startOfLocalDay(sel.customEnd);
  const lo = a.getTime() <= b.getTime() ? a : b;
  const hi = a.getTime() <= b.getTime() ? b : a;
  const showYear =
    lo.getFullYear() !== today.getFullYear() || hi.getFullYear() !== today.getFullYear();
  if (showYear) {
    return `${MONTH_SHORT[lo.getMonth()]} ${lo.getDate()}, ${lo.getFullYear()} - ${MONTH_SHORT[hi.getMonth()]} ${hi.getDate()}, ${hi.getFullYear()}`;
  }
  return `${MONTH_SHORT[lo.getMonth()]} ${lo.getDate()} - ${MONTH_SHORT[hi.getMonth()]} ${hi.getDate()}`;
}

function buildCalendarCells(year: number, month: number): Date[] {
  const firstOfMonth = new Date(year, month, 1);
  const offset = firstOfMonth.getDay(); // 0 = Sun
  const gridStart = new Date(year, month, 1 - offset);
  return Array.from({ length: 42 }, (_, idx) => addDays(gridStart, idx));
}

export function UsageCalendarBar({
  selection,
  onChange,
  networks,
  selectedNetwork,
  currentNetworkName,
  onSelectNetwork,
  onSetNetworkGroup,
}: UsageCalendarBarProps) {
  const today = startOfLocalDay(new Date());
  const todayKey = dayKey(today);

  const [calOpen, setCalOpen] = useState(false);
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [viewYear, setViewYear] = useState(selection.anchor.getFullYear());
  const [viewMonth, setViewMonth] = useState(selection.anchor.getMonth());
  const [hoverDay, setHoverDay] = useState<Date | null>(null);
  const [customDraftStart, setCustomDraftStart] = useState<Date | null>(null);

  const calWrapRef = useRef<HTMLDivElement | null>(null);
  const modeWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!calOpen && !modeMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (calOpen && calWrapRef.current && !calWrapRef.current.contains(target)) {
        setCalOpen(false);
        setCustomDraftStart(null);
      }
      if (modeMenuOpen && modeWrapRef.current && !modeWrapRef.current.contains(target)) {
        setModeMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setCalOpen(false);
        setModeMenuOpen(false);
        setCustomDraftStart(null);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [calOpen, modeMenuOpen]);

  const cells = useMemo(() => buildCalendarCells(viewYear, viewMonth), [viewYear, viewMonth]);

  const canStepForward = useMemo(() => {
    if (selection.mode === "day") {
      return dayKey(selection.anchor) < todayKey;
    }
    if (selection.mode === "week") {
      return dayKey(startOfLocalWeek(selection.anchor)) < dayKey(startOfLocalWeek(today));
    }
    if (selection.mode === "month") {
      return (
        selection.anchor.getFullYear() < today.getFullYear() ||
        (selection.anchor.getFullYear() === today.getFullYear() &&
          selection.anchor.getMonth() < today.getMonth())
      );
    }
    return false;
  }, [selection, today, todayKey]);

  const stepPeriod = (delta: -1 | 1) => {
    if (delta === 1 && !canStepForward) return;
    if (selection.mode === "day") {
      const next = addDays(selection.anchor, delta);
      if (dayKey(next) <= todayKey) {
        onChange({ ...selection, anchor: next });
      }
    } else if (selection.mode === "week") {
      const next = addDays(startOfLocalWeek(selection.anchor), delta * 7);
      if (dayKey(next) <= dayKey(startOfLocalWeek(today))) {
        onChange({ ...selection, anchor: next });
      }
    } else if (selection.mode === "month") {
      const next = new Date(selection.anchor.getFullYear(), selection.anchor.getMonth() + delta, 1);
      if (
        next.getFullYear() < today.getFullYear() ||
        (next.getFullYear() === today.getFullYear() && next.getMonth() <= today.getMonth())
      ) {
        onChange({ ...selection, anchor: next });
      }
    }
  };

  const openCalendar = () => {
    const focusDate = selection.mode === "custom" ? selection.customEnd : selection.anchor;
    setViewYear(focusDate.getFullYear());
    setViewMonth(focusDate.getMonth());
    setCustomDraftStart(null);
    setHoverDay(null);
    setModeMenuOpen(false);
    setCalOpen((o) => !o);
  };

  const canGoNextCalendarMonth =
    viewYear < today.getFullYear() ||
    (viewYear === today.getFullYear() && viewMonth < today.getMonth());

  const shiftCalendarMonth = (delta: -1 | 1) => {
    if (delta === 1 && !canGoNextCalendarMonth) return;
    const d = new Date(viewYear, viewMonth + delta, 1);
    setViewYear(d.getFullYear());
    setViewMonth(d.getMonth());
  };

  const handleCellClick = (cellDate: Date) => {
    const ck = dayKey(cellDate);
    if (ck > todayKey) return;

    if (selection.mode === "day") {
      onChange({ ...selection, anchor: startOfLocalDay(cellDate) });
      setCalOpen(false);
      return;
    }

    if (selection.mode === "week") {
      onChange({ ...selection, anchor: startOfLocalWeek(cellDate) });
      setCalOpen(false);
      return;
    }

    if (selection.mode === "custom") {
      if (!customDraftStart) {
        setCustomDraftStart(startOfLocalDay(cellDate));
      } else {
        const a = customDraftStart;
        const b = startOfLocalDay(cellDate);
        const lo = a.getTime() <= b.getTime() ? a : b;
        const hi = a.getTime() <= b.getTime() ? b : a;
        onChange({
          ...selection,
          anchor: hi,
          customStart: lo,
          customEnd: hi,
        });
        setCustomDraftStart(null);
        setCalOpen(false);
      }
    }
  };

  // Active selection bounds for visual highlighting
  const selWeekStartKey = dayKey(startOfLocalWeek(selection.anchor));
  const selWeekEndKey = dayKey(endOfLocalWeek(selection.anchor));
  const hoverWeekStartKey = hoverDay ? dayKey(startOfLocalWeek(hoverDay)) : null;
  const hoverWeekEndKey = hoverDay ? dayKey(endOfLocalWeek(hoverDay)) : null;

  const customRangeBounds = useMemo(() => {
    if (customDraftStart) {
      const a = dayKey(customDraftStart);
      const b = hoverDay && dayKey(hoverDay) <= todayKey ? dayKey(hoverDay) : a;
      return { lo: Math.min(a, b), hi: Math.max(a, b) };
    }
    const a = dayKey(selection.customStart);
    const b = dayKey(selection.customEnd);
    return { lo: Math.min(a, b), hi: Math.max(a, b) };
  }, [customDraftStart, hoverDay, selection.customStart, selection.customEnd, todayKey]);

  const monthChoices = useMemo(() => {
    const maxMonth = viewYear === today.getFullYear() ? today.getMonth() : 11;
    return Array.from({ length: maxMonth + 1 }, (_, m) => m);
  }, [viewYear, today]);

  const periodLabel: Record<UsagePeriodMode, string> = {
    day: "Day",
    week: "Week",
    month: "Month",
    custom: "Custom",
  };

  return (
    <div className="subbar usage-subbar">
      {/* Left: Per-network filter & grouping */}
      <div className="usage-bar-left">
        <NetworkPicker
          networks={networks}
          selectedNetwork={selectedNetwork}
          currentNetworkName={currentNetworkName}
          onSelectNetwork={onSelectNetwork}
          onSetNetworkGroup={onSetNetworkGroup}
        />
      </div>

      {/* Center: Prev / Date Picker / Next */}
      <div className="usage-bar-center" ref={calWrapRef}>
        {selection.mode !== "custom" && (
          <button
            type="button"
            className="cal-step-btn"
            aria-label={`Previous ${selection.mode}`}
            title={`Previous ${selection.mode}`}
            onClick={() => stepPeriod(-1)}
          >
            <ChevronLeft size={14} />
          </button>
        )}

        <button
          type="button"
          className={`cal-date-trigger ${calOpen ? "open" : ""}`}
          onClick={openCalendar}
          aria-expanded={calOpen}
          title="Click to pick date or range"
        >
          {formatSelectionLabel(selection, today)}
        </button>

        {selection.mode !== "custom" && (
          <button
            type="button"
            className="cal-step-btn"
            aria-label={`Next ${selection.mode}`}
            title={`Next ${selection.mode}`}
            disabled={!canStepForward}
            onClick={() => stepPeriod(1)}
          >
            <ChevronRight size={14} />
          </button>
        )}

        {calOpen && selection.mode === "month" && (
          <div className="cal-popover cal-month-popover">
            <div className="cal-header">
              <button
                type="button"
                className="cal-nav-btn"
                aria-label="Previous year"
                onClick={() => setViewYear((y) => y - 1)}
              >
                <ChevronLeft size={15} />
              </button>
              <span className="cal-month-title">{viewYear}</span>
              <button
                type="button"
                className="cal-nav-btn"
                aria-label="Next year"
                disabled={viewYear >= today.getFullYear()}
                onClick={() => setViewYear((y) => Math.min(today.getFullYear(), y + 1))}
              >
                <ChevronRight size={15} />
              </button>
            </div>
            <div className="cal-month-list subtle-scroll">
              {monthChoices.map((m) => {
                const isSelected =
                  selection.anchor.getFullYear() === viewYear &&
                  selection.anchor.getMonth() === m;
                return (
                  <button
                    key={m}
                    type="button"
                    className={`cal-month-item ${isSelected ? "selected" : ""}`}
                    onClick={() => {
                      onChange({
                        ...selection,
                        anchor: new Date(viewYear, m, 1),
                      });
                      setCalOpen(false);
                    }}
                  >
                    {MONTH_NAMES[m]} {viewYear}
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {calOpen && selection.mode !== "month" && (
          <div className="cal-popover">
            <div className="cal-header">
              <button
                type="button"
                className="cal-nav-btn"
                aria-label="Previous month"
                onClick={() => shiftCalendarMonth(-1)}
              >
                <ChevronLeft size={15} />
              </button>
              <span className="cal-month-title">
                {MONTH_NAMES[viewMonth].toUpperCase()} {viewYear}
              </span>
              <button
                type="button"
                className="cal-nav-btn"
                aria-label="Next month"
                disabled={!canGoNextCalendarMonth}
                onClick={() => shiftCalendarMonth(1)}
              >
                <ChevronRight size={15} />
              </button>
            </div>

            <div className="cal-weekdays">
              {WEEKDAYS.map((wd) => (
                <span key={wd}>{wd}</span>
              ))}
            </div>

            <div className="cal-grid" onMouseLeave={() => setHoverDay(null)}>
              {cells.map((cellDate) => {
                const ck = dayKey(cellDate);
                const isFuture = ck > todayKey;
                const isToday = ck === todayKey;
                const isOtherMonth = cellDate.getMonth() !== viewMonth;

                let isSelected = false;
                let isWeekHover = false;

                if (selection.mode === "day") {
                  isSelected = ck === dayKey(selection.anchor);
                } else if (selection.mode === "week") {
                  isSelected = !isFuture && ck >= selWeekStartKey && ck <= selWeekEndKey;
                  if (
                    !isFuture &&
                    hoverWeekStartKey !== null &&
                    hoverWeekEndKey !== null &&
                    ck >= hoverWeekStartKey &&
                    ck <= hoverWeekEndKey
                  ) {
                    isWeekHover = true;
                  }
                } else if (selection.mode === "custom") {
                  isSelected =
                    !isFuture && ck >= customRangeBounds.lo && ck <= customRangeBounds.hi;
                }

                return (
                  <button
                    key={ck}
                    type="button"
                    disabled={isFuture}
                    className={[
                      "cal-cell",
                      isOtherMonth ? "other-month" : "",
                      isFuture ? "future" : "",
                      isToday ? "today" : "",
                      isSelected ? "selected" : "",
                      isWeekHover && !isSelected ? "week-hover" : "",
                    ]
                      .filter(Boolean)
                      .join(" ")}
                    onMouseEnter={() => {
                      if (!isFuture) setHoverDay(cellDate);
                    }}
                    onClick={() => handleCellClick(cellDate)}
                  >
                    {cellDate.getDate()}
                  </button>
                );
              })}
            </div>

            <div className="cal-footer">
              {selection.mode === "custom" ? (
                <span className="cal-hint-text">
                  {customDraftStart
                    ? "Click an end date to complete range"
                    : "Click a start date, then an end date"}
                </span>
              ) : (
                <button
                  type="button"
                  className="cal-today-btn"
                  onClick={() => {
                    onChange({
                      ...selection,
                      anchor: selection.mode === "week" ? startOfLocalWeek(today) : today,
                    });
                    setCalOpen(false);
                  }}
                >
                  Jump to {selection.mode === "week" ? "This Week" : "Today"}
                </button>
              )}
            </div>
          </div>
        )}
      </div>

      {/* Right: Day / Week / Month / Custom mode selector */}
      <div className="usage-bar-right" ref={modeWrapRef}>
        <button
          type="button"
          className="period-mode-trigger"
          onClick={() => {
            setCalOpen(false);
            setModeMenuOpen((v) => !v);
          }}
          aria-expanded={modeMenuOpen}
        >
          <span>{periodLabel[selection.mode]}</span>
          <ChevronDown size={13} />
        </button>

        {modeMenuOpen && (
          <div className="period-mode-menu" role="menu">
            {(["day", "week", "month", "custom"] as UsagePeriodMode[]).map((mode) => (
              <button
                key={mode}
                type="button"
                role="menuitemradio"
                aria-checked={selection.mode === mode}
                className={selection.mode === mode ? "active" : ""}
                onClick={() => {
                  const nextSel: UsageDateSelection = {
                    ...selection,
                    mode,
                    anchor:
                      mode === "month"
                        ? new Date(selection.anchor.getFullYear(), selection.anchor.getMonth(), 1)
                        : mode === "week"
                          ? startOfLocalWeek(selection.anchor)
                          : selection.anchor,
                  };
                  onChange(nextSel);
                  setModeMenuOpen(false);
                  if (mode === "custom") {
                    setViewYear(nextSel.customEnd.getFullYear());
                    setViewMonth(nextSel.customEnd.getMonth());
                    setCustomDraftStart(null);
                    setCalOpen(true);
                  }
                }}
              >
                <span className="period-check">
                  {selection.mode === mode && <Check size={13} />}
                </span>
                <span>{periodLabel[mode]}</span>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
