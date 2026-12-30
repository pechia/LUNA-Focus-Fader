import React from "react";
import type { Language } from "../types/audio";
import { formatPauseRemaining } from "../lib/format";
import { getStrings } from "../lib/i18n";

interface HeaderProps {
  language: Language;
  paused: boolean;
  pauseUntilEpochMs: number | null;
  nowEpochMs: number;
  alwaysOnTop: boolean;
  availableUpdateVersion: string | null;
  onSetPaused: (paused: boolean) => void;
  onToggleAlwaysOnTop: () => void;
  onOpenSettings: () => void;
  onOpenUpdateModal: () => void;
  onDismissUpdatePill: () => void;
}

export const Header: React.FC<HeaderProps> = React.memo(function Header({
  language,
  paused,
  pauseUntilEpochMs,
  nowEpochMs,
  alwaysOnTop,
  availableUpdateVersion,
  onSetPaused,
  onToggleAlwaysOnTop,
  onOpenSettings,
  onOpenUpdateModal,
  onDismissUpdatePill,
}) {
  const t = getStrings(language);
  const remaining = paused ? formatPauseRemaining(pauseUntilEpochMs, nowEpochMs) : null;

  return (
    <header className="luna-header" data-tauri-drag-region>
      <div className="brand-lockup" data-tauri-drag-region>
        <span className="brand-luna" data-tauri-drag-region>
          LUNA
        </span>
        <span className="brand-title" data-tauri-drag-region>
          FOCUS FADER
        </span>
      </div>

      {availableUpdateVersion && (
        <div className="update-pill-group">
          <button
            type="button"
            className="update-pill-btn"
            onClick={onOpenUpdateModal}
            title={t.updatePillLabel(availableUpdateVersion)}
          >
            <span className="update-pill-dot" aria-hidden="true" />
            <span className="update-pill-text">
              {t.updatePillLabel(availableUpdateVersion)}
            </span>
          </button>
          <button
            type="button"
            className="update-pill-dismiss"
            onClick={onDismissUpdatePill}
            title={t.closeLabel}
            aria-label={t.closeLabel}
          >
            ×
          </button>
        </div>
      )}

      <div className="header-controls">
        <div
          className="status-indicator"
          title={paused ? (remaining ? `PAUSED (${remaining})` : "PAUSED") : "ACTIVE"}
        >
          {remaining && <span className="pause-countdown">{remaining}</span>}
          <span
            className={`status-dot ${paused ? "is-paused" : ""}`}
            aria-label={paused ? "PAUSED" : "ACTIVE"}
          />
        </div>

        <div className="pause-segmented" role="group" aria-label={t.automationStateAria}>
          <button
            type="button"
            className={`pause-seg-btn ${!paused ? "is-active is-running" : ""}`}
            onClick={() => {
              if (paused) onSetPaused(false);
            }}
            aria-pressed={!paused}
          >
            ACTIVE
          </button>
          <button
            type="button"
            className={`pause-seg-btn ${paused ? "is-active is-paused" : ""}`}
            onClick={() => {
              if (!paused) onSetPaused(true);
            }}
            aria-pressed={paused}
          >
            PAUSED
          </button>
        </div>

        <button
          type="button"
          className={`icon-btn pin-btn ${alwaysOnTop ? "is-active" : ""}`}
          onClick={onToggleAlwaysOnTop}
          aria-pressed={alwaysOnTop}
          title={alwaysOnTop ? t.pinOnTitle : t.pinOffTitle}
          aria-label={t.pinAria}
        >
          <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path
              d="M9.8 2.4L13.6 6.2L11.2 7.4L9.2 10.6L5.4 6.8L8.6 4.8L9.8 2.4Z"
              stroke="currentColor"
              strokeWidth="1.35"
              strokeLinejoin="round"
              fill={alwaysOnTop ? "currentColor" : "none"}
              fillOpacity={alwaysOnTop ? "0.88" : "0"}
            />
            <path
              d="M7.3 8.7L2.6 13.4"
              stroke="currentColor"
              strokeWidth="1.45"
              strokeLinecap="round"
            />
          </svg>
        </button>

        <button
          type="button"
          className="icon-btn"
          onClick={onOpenSettings}
          title={t.settingsTitle}
          aria-label={t.settingsAria}
        >
          <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <circle cx="8" cy="8" r="2.3" stroke="currentColor" strokeWidth="1.4" />
            <path
              d="M8 1.8V3.2M8 12.8V14.2M1.8 8H3.2M12.8 8H14.2M3.6 3.6L4.6 4.6M11.4 11.4L12.4 12.4M12.4 3.6L11.4 4.6M4.6 11.4L3.6 12.4"
              stroke="currentColor"
              strokeWidth="1.4"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>
    </header>
  );
});
