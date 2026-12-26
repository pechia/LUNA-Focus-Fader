import React, { useEffect, useRef, useState } from "react";
import type { BackgroundMode, Language } from "../types/audio";
import {
  clampDelaySeconds,
  DELAY_MAX,
  DELAY_MIN,
  DUCK_MAX,
  DUCK_MIN,
  formatModePillLabel,
  stepDuckPercent,
} from "../lib/format";
import { getStrings } from "../lib/i18n";

interface ModeDropdownProps {
  language: Language;
  mode: BackgroundMode;
  duckPercent: number;
  delayEnabled: boolean;
  delaySeconds: number;
  linked: boolean;
  onSelectMode: (mode: BackgroundMode) => void;
  onChangeDuckPercent: (nextPercent: number) => void;
  onToggleDelayEnabled: (enabled: boolean) => void;
  onChangeDelaySeconds: (nextSeconds: number) => void;
}

const MODE_OPTIONS: readonly { value: BackgroundMode; label: string }[] = [
  { value: "duck", label: "DUCK" },
  { value: "mute", label: "MUTE" },
];

/**
 * Single fixed-width pill displaying the current background mode (plus compact
 * delay badge like "30s" when delaySeconds > 0).
 * Clicking opens a smooth dropdown list with DUCK TO stepper above the mode
 * options and per-app activation delay below a divider.
 */
export const ModeDropdown: React.FC<ModeDropdownProps> = React.memo(function ModeDropdown({
  language,
  mode,
  duckPercent,
  delayEnabled,
  delaySeconds,
  linked,
  onSelectMode,
  onChangeDuckPercent,
  onToggleDelayEnabled,
  onChangeDelaySeconds,
}) {
  const t = getStrings(language);
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  const safeDelay = clampDelaySeconds(delaySeconds);
  const showDelayBadge = delayEnabled && safeDelay > 0;
  const pillTitle =
    (mode === "duck" ? `${t.duckToLabel} ${duckPercent}%` : formatModePillLabel(mode)) +
    (showDelayBadge ? t.delayPillSuffix(safeDelay) : "");

  return (
    <div className="mode-picker" ref={rootRef}>
      <button
        type="button"
        className={`mode-pill-btn mode-${mode} ${!linked ? "is-unlinked" : ""}`}
        onClick={() => setOpen((prev) => !prev)}
        aria-haspopup="listbox"
        aria-expanded={open}
        title={pillTitle}
      >
        <span className="mode-pill-content">
          <span className="mode-pill-label">{formatModePillLabel(mode)}</span>
          {showDelayBadge && (
            <span className="mode-pill-delay" data-testid="mode-delay-badge">
              {safeDelay}s
            </span>
          )}
        </span>
        <svg width="9" height="9" viewBox="0 0 10 10" fill="none" aria-hidden="true">
          <path
            d="M2.2 6.2L5 3.4L7.8 6.2"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      </button>

      {open && (
        <div className="mode-popover" role="dialog" aria-label={t.backgroundBehaviorAria}>
          {mode === "duck" && (
            <div className="duck-stepper-block" data-testid="duck-stepper">
              <span className="duck-stepper-label">{t.duckToLabel}</span>
              <div className="duck-stepper-row">
                <button
                  type="button"
                  className="stepper-btn"
                  disabled={duckPercent <= DUCK_MIN}
                  onClick={() => onChangeDuckPercent(stepDuckPercent(duckPercent, -1))}
                  aria-label={t.decreaseDuckAria}
                >
                  −
                </button>
                <span key={duckPercent} className="duck-stepper-val is-rolling">
                  {duckPercent}%
                </span>
                <button
                  type="button"
                  className="stepper-btn"
                  disabled={duckPercent >= DUCK_MAX}
                  onClick={() => onChangeDuckPercent(stepDuckPercent(duckPercent, 1))}
                  aria-label={t.increaseDuckAria}
                >
                  +
                </button>
              </div>
            </div>
          )}

          <div className="mode-options-list" role="listbox">
            {MODE_OPTIONS.map((opt) => {
              const selected = opt.value === mode;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="option"
                  aria-selected={selected}
                  className={`mode-option-btn ${selected ? "is-selected" : ""}`}
                  onClick={() => {
                    onSelectMode(opt.value);
                  }}
                >
                  <span>{opt.label}</span>
                  {selected && (
                    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
                      <path
                        d="M2 5.2L4.2 7.4L8.2 2.8"
                        stroke="currentColor"
                        strokeWidth="1.5"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    </svg>
                  )}
                </button>
              );
            })}
          </div>

          <div className="mode-popover-divider" />

          <div className="duck-stepper-block delay-stepper-block" data-testid="delay-stepper">
            <div className="delay-header-row">
              <span className="duck-stepper-label" title={t.delayTitle}>
                {t.delayLabel}
              </span>
              <button
                type="button"
                role="switch"
                aria-checked={delayEnabled}
                aria-label={t.delayToggleAria}
                className={`delay-mini-switch ${delayEnabled ? "is-on" : ""}`}
                onClick={() => onToggleDelayEnabled(!delayEnabled)}
              >
                <span className="delay-mini-knob" />
              </button>
            </div>
            <div className={`duck-stepper-row delay-controls-row ${!delayEnabled ? "is-disabled" : ""}`}>
              <button
                type="button"
                className="stepper-btn"
                disabled={!delayEnabled || safeDelay <= DELAY_MIN}
                onClick={() => onChangeDelaySeconds(clampDelaySeconds(safeDelay - 1))}
                aria-label={t.decreaseDelayAria}
              >
                −
              </button>
              <div className={`delay-input-wrap ${!delayEnabled ? "is-disabled" : ""}`}>
                <input
                  type="number"
                  className="delay-number-input"
                  min={DELAY_MIN}
                  max={DELAY_MAX}
                  step={1}
                  value={safeDelay}
                  disabled={!delayEnabled}
                  tabIndex={delayEnabled ? 0 : -1}
                  aria-label={t.delayInputAria}
                  onChange={(e) => {
                    if (!delayEnabled) return;
                    const parsed = Number(e.target.value);
                    onChangeDelaySeconds(clampDelaySeconds(Number.isFinite(parsed) ? parsed : 0));
                  }}
                />
                <span className="delay-unit">s</span>
              </div>
              <button
                type="button"
                className="stepper-btn"
                disabled={!delayEnabled || safeDelay >= DELAY_MAX}
                onClick={() => onChangeDelaySeconds(clampDelaySeconds(safeDelay + 1))}
                aria-label={t.increaseDelayAria}
              >
                +
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
});
