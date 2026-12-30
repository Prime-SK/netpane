import { Globe, Home } from "lucide-react";

const COUNTRY_NAMES: Record<string, string> = {
  US: "United States",
  GB: "United Kingdom",
  DE: "Germany",
  FR: "France",
  NL: "Netherlands",
  SG: "Singapore",
  IN: "India",
  LK: "Sri Lanka",
  JP: "Japan",
  AU: "Australia",
  CA: "Canada",
  CH: "Switzerland",
  SE: "Sweden",
  IE: "Ireland",
  FI: "Finland",
  KR: "South Korea",
  BR: "Brazil",
  HK: "Hong Kong",
  TW: "Taiwan",
  CN: "China",
  PL: "Poland",
  IT: "Italy",
  ES: "Spain",
  NO: "Norway",
  DK: "Denmark",
  BE: "Belgium",
  AT: "Austria",
  NZ: "New Zealand",
  EU: "European Union",
};

export function countryDisplayName(code: string | null | undefined): string {
  if (!code) return "Remote Host";
  const upper = code.toUpperCase();
  return COUNTRY_NAMES[upper] ? `${COUNTRY_NAMES[upper]} (${upper})` : upper;
}

interface CountryFlagProps {
  code?: string | null;
  isLan?: boolean;
}

/**
 * Crisp inline SVG mini-flag badge (renders reliably on Windows where Segoe UI Emoji
 * renders flag emoji as plain two-letter text instead of colored flags).
 */
export function CountryFlag({ code, isLan }: CountryFlagProps) {
  if (isLan) {
    return (
      <span className="flag-wrap" title="Local Network (LAN)">
        <Home size={13} className="app-ico-fallback" />
      </span>
    );
  }

  const cc = code?.trim().toUpperCase();
  if (!cc || cc.length !== 2) {
    return (
      <span className="flag-wrap" title="Remote Host">
        <Globe size={13} className="app-ico-fallback" />
      </span>
    );
  }

  const title = countryDisplayName(cc);

  const svg = (() => {
    switch (cc) {
      case "US":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#b91c1c" />
            <rect y="2" width="18" height="2" fill="#f8fafc" />
            <rect y="6" width="18" height="2" fill="#f8fafc" />
            <rect y="10" width="18" height="2" fill="#f8fafc" />
            <rect width="8" height="6.5" fill="#1d4ed8" />
          </svg>
        );
      case "SG":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="6" fill="#dc2626" />
            <rect y="6" width="18" height="6" fill="#f8fafc" />
            <circle cx="4.5" cy="3" r="1.8" fill="#f8fafc" />
            <circle cx="5.2" cy="3" r="1.4" fill="#dc2626" />
          </svg>
        );
      case "IN":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="4" fill="#f97316" />
            <rect y="4" width="18" height="4" fill="#f8fafc" />
            <rect y="8" width="18" height="4" fill="#16a34a" />
            <circle cx="9" cy="6" r="1.3" fill="#1d4ed8" />
          </svg>
        );
      case "LK":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#eab308" />
            <rect x="1" y="1" width="2.2" height="10" fill="#15803d" />
            <rect x="3.4" y="1" width="2.2" height="10" fill="#ea580c" />
            <rect x="6.5" y="1" width="10.5" height="10" fill="#881337" />
            <circle cx="11.8" cy="6" r="2.2" fill="#eab308" />
          </svg>
        );
      case "DE":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="4" fill="#18181b" />
            <rect y="4" width="18" height="4" fill="#dc2626" />
            <rect y="8" width="18" height="4" fill="#facc15" />
          </svg>
        );
      case "FR":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="6" height="12" fill="#1d4ed8" />
            <rect x="6" width="6" height="12" fill="#f8fafc" />
            <rect x="12" width="6" height="12" fill="#dc2626" />
          </svg>
        );
      case "NL":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="4" fill="#b91c1c" />
            <rect y="4" width="18" height="4" fill="#f8fafc" />
            <rect y="8" width="18" height="4" fill="#1d4ed8" />
          </svg>
        );
      case "GB":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#1e3a8a" />
            <path d="M0,0 L18,12 M18,0 L0,12" stroke="#f8fafc" strokeWidth="2.4" />
            <path d="M9,0 V12 M0,6 H18" stroke="#f8fafc" strokeWidth="3.2" />
            <path d="M9,0 V12 M0,6 H18" stroke="#dc2626" strokeWidth="1.8" />
          </svg>
        );
      case "IE":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="6" height="12" fill="#16a34a" />
            <rect x="6" width="6" height="12" fill="#f8fafc" />
            <rect x="12" width="6" height="12" fill="#f97316" />
          </svg>
        );
      case "FI":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#f8fafc" />
            <rect x="5" width="3" height="12" fill="#1d4ed8" />
            <rect y="4.5" width="18" height="3" fill="#1d4ed8" />
          </svg>
        );
      case "SE":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#1d4ed8" />
            <rect x="5" width="2.5" height="12" fill="#facc15" />
            <rect y="4.75" width="18" height="2.5" fill="#facc15" />
          </svg>
        );
      case "CH":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#dc2626" />
            <rect x="7.5" y="2.5" width="3" height="7" fill="#f8fafc" />
            <rect x="5.5" y="4.5" width="7" height="3" fill="#f8fafc" />
          </svg>
        );
      case "JP":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#f8fafc" />
            <circle cx="9" cy="6" r="3.2" fill="#dc2626" />
          </svg>
        );
      case "KR":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#f8fafc" />
            <circle cx="9" cy="6" r="3" fill="#dc2626" />
            <path d="M6,6 A3,3 0 0,0 12,6 Z" fill="#1d4ed8" />
          </svg>
        );
      case "CA":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="4.5" height="12" fill="#dc2626" />
            <rect x="4.5" width="9" height="12" fill="#f8fafc" />
            <rect x="13.5" width="4.5" height="12" fill="#dc2626" />
            <circle cx="9" cy="6" r="2" fill="#dc2626" />
          </svg>
        );
      case "AU":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#1e3a8a" />
            <rect width="8" height="5.5" fill="#1d4ed8" />
            <path d="M4,0 V5.5 M0,2.75 H8" stroke="#f8fafc" strokeWidth="1.6" />
            <path d="M4,0 V5.5 M0,2.75 H8" stroke="#dc2626" strokeWidth="0.9" />
            <circle cx="13.5" cy="4" r="1" fill="#f8fafc" />
            <circle cx="14.5" cy="8" r="1" fill="#f8fafc" />
          </svg>
        );
      case "BR":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#15803d" />
            <polygon points="9,1.5 16,6 9,10.5 2,6" fill="#facc15" />
            <circle cx="9" cy="6" r="2.2" fill="#1d4ed8" />
          </svg>
        );
      case "CN":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#dc2626" />
            <circle cx="4" cy="3.8" r="1.6" fill="#facc15" />
          </svg>
        );
      case "HK":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#dc2626" />
            <circle cx="9" cy="6" r="2.4" fill="#f8fafc" />
          </svg>
        );
      case "TW":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#dc2626" />
            <rect width="8.5" height="6" fill="#1e3a8a" />
            <circle cx="4.25" cy="3" r="1.6" fill="#f8fafc" />
          </svg>
        );
      case "EU":
        return (
          <svg viewBox="0 0 18 12" width="16" height="11" className="flag-svg" aria-hidden="true">
            <rect width="18" height="12" fill="#1d4ed8" />
            <circle cx="9" cy="6" r="3.4" fill="none" stroke="#facc15" strokeWidth="1.2" strokeDasharray="1.2 1.2" />
          </svg>
        );
      default:
        return null;
    }
  })();

  if (svg) {
    return (
      <span className="flag-wrap" title={title}>
        {svg}
      </span>
    );
  }

  return (
    <span className="flag-code-pill" title={title}>
      {cc}
    </span>
  );
}
