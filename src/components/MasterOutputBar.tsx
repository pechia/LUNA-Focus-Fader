import React, { useCallback, useEffect, useRef, useState } from "react";
import type { Language, MasterOutputDto } from "../types/audio";
import { clampVolumePercent } from "../lib/format";
import { getStrings } from "../lib/i18n";

interface MasterOutputBarProps {
  language: Language;
  master: MasterOutputDto;
  onMasterVolumeChange: (volumePercent: number) => void;
  onMasterMuteToggle: (muted: boolean) => void;
  onSelectOutputDevice: (deviceId: string) => void;
}

/**
 * Interactive default output device switcher + master volume slider & mute control.
 * Preserves the compact single-row LUNA footer layout with fixed widths and
 * decelerating transitions.
 */
export const MasterOutputBar: React.FC<MasterOutputBarProps> = React.memo(
  function MasterOutputBar({
    language,
    master,
    onMasterVolumeChange,
    onMasterMuteToggle,
    onSelectOutputDevice,
  }) {
    const t = getStrings(language);
    const [menuOpen, setMenuOpen] = useState(false);
    const [dragging, setDragging] = useState(false);
    const [dragPercent, setDragPercent] = useState<number | null>(null);
    const popoverRef = useRef<HTMLDivElement>(null);
    const trackRef = useRef<HTMLDivElement>(null);
    const isDraggingRef = useRef(false);
    const dragHoldUntilRef = useRef(0);
    const lastSentRef = useRef<number>(-1);

    const effectivePercent =
      (dragging || Date.now() < dragHoldUntilRef.current) && dragPercent !== null
        ? dragPercent
        : master.volumePercent;
    const visualPercent = !dragging && master.muted ? 0 : effectivePercent;
    const scaleX = Math.max(0, Math.min(1, visualPercent / 100));

    // Close device picker on outside click, Escape, or window blur
    useEffect(() => {
      if (!menuOpen) return;
      const onKeyDown = (e: KeyboardEvent) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          e.preventDefault();
          setMenuOpen(false);
        }
      };
      const onBlur = () => setMenuOpen(false);
      window.addEventListener("keydown", onKeyDown, true);
      window.addEventListener("blur", onBlur);
      return () => {
        window.removeEventListener("keydown", onKeyDown, true);
        window.removeEventListener("blur", onBlur);
      };
    }, [menuOpen]);

    const commitPointer = useCallback(
      (clientX: number) => {
        const el = trackRef.current;
        if (!el) return;
        const rect = el.getBoundingClientRect();
        if (rect.width <= 0) return;
        const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
        const pct = clampVolumePercent(Math.round(ratio * 100));
        setDragPercent(pct);
        if (pct !== lastSentRef.current) {
          lastSentRef.current = pct;
          onMasterVolumeChange(pct);
        }
      },
      [onMasterVolumeChange],
    );

    const handlePointerDown = useCallback(
      (e: React.PointerEvent<HTMLDivElement>) => {
        if (e.button !== 0) return;
        e.preventDefault();
        isDraggingRef.current = true;
        try {
          e.currentTarget.setPointerCapture(e.pointerId);
        } catch {
          // Ignore unsupported synthetic pointer capture
        }
        setDragging(true);
        commitPointer(e.clientX);
      },
      [commitPointer],
    );

    const handlePointerMove = useCallback(
      (e: React.PointerEvent<HTMLDivElement>) => {
        if (!isDraggingRef.current) return;
        e.preventDefault();
        commitPointer(e.clientX);
      },
      [commitPointer],
    );

    const handlePointerUp = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
      if (!isDraggingRef.current) return;
      isDraggingRef.current = false;
      try {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
      } catch {
        // Ignore release errors
      }
      dragHoldUntilRef.current = Date.now() + 250;
      setDragging(false);
      lastSentRef.current = -1;
    }, []);

    const handleWheel = useCallback(
      (e: React.WheelEvent<HTMLDivElement>) => {
        e.preventDefault();
        const delta = e.deltaY < 0 ? 2 : -2;
        onMasterVolumeChange(clampVolumePercent(effectivePercent + delta));
      },
      [effectivePercent, onMasterVolumeChange],
    );

    const handleKeyDown = useCallback(
      (e: React.KeyboardEvent<HTMLDivElement>) => {
        let step = 0;
        if (e.key === "ArrowRight" || e.key === "ArrowUp") step = e.shiftKey ? 5 : 2;
        else if (e.key === "ArrowLeft" || e.key === "ArrowDown") step = e.shiftKey ? -5 : -2;
        else if (e.key === "Home") {
          e.preventDefault();
          onMasterVolumeChange(0);
          return;
        } else if (e.key === "End") {
          e.preventDefault();
          onMasterVolumeChange(100);
          return;
        } else {
          return;
        }
        e.preventDefault();
        onMasterVolumeChange(clampVolumePercent(effectivePercent + step));
      },
      [effectivePercent, onMasterVolumeChange],
    );

    const hasMultipleDevices = master.devices.length > 0;

    return (
      <footer className="master-footer" aria-label={t.defaultOutputAria}>
        <div className="master-device-info" ref={popoverRef}>
          <button
            type="button"
            className={`master-device-btn ${menuOpen ? "is-open" : ""}`}
            onClick={() => hasMultipleDevices && setMenuOpen((prev) => !prev)}
            aria-haspopup="listbox"
            aria-expanded={menuOpen}
            aria-label={t.switchOutputAria}
            title={t.switchOutputTitle(master.friendlyName)}
          >
            <span className="master-tag">OUT</span>
            <span className="master-device-name">{master.friendlyName}</span>
            {hasMultipleDevices && (
              <svg
                className={`master-device-chevron ${menuOpen ? "is-open" : ""}`}
                width="10"
                height="10"
                viewBox="0 0 12 12"
                fill="none"
                aria-hidden="true"
              >
                <path
                  d="M3 7.5L6 4.5L9 7.5"
                  stroke="currentColor"
                  strokeWidth="1.4"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </svg>
            )}
          </button>

          {menuOpen && hasMultipleDevices && (
            <>
              <div
                className="master-device-backdrop"
                aria-hidden="true"
                onPointerDown={() => setMenuOpen(false)}
                onClick={() => setMenuOpen(false)}
              />
              <div className="master-device-popover" role="listbox" aria-label={t.outputDevicesAria}>
                {master.devices.map((dev) => {
                  const selected = dev.deviceId === master.deviceId || dev.isDefault;
                  return (
                    <button
                      key={dev.deviceId}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      className={`master-device-option ${selected ? "is-selected" : ""}`}
                      onClick={() => {
                        setMenuOpen(false);
                        if (dev.deviceId !== master.deviceId) {
                          onSelectOutputDevice(dev.deviceId);
                        }
                      }}
                    >
                      <span className={`master-device-dot ${selected ? "is-on" : ""}`} />
                      <span className="master-device-option-label">{dev.friendlyName}</span>
                    </button>
                  );
                })}
              </div>
            </>
          )}
        </div>

        <div className="master-level-group">
          <div
            ref={trackRef}
            className={`master-slider-hit ${dragging ? "is-dragging" : ""} ${
              master.muted ? "is-muted" : ""
            }`}
            role="slider"
            tabIndex={0}
            aria-label={t.masterVolumeAria}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={effectivePercent}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onPointerCancel={handlePointerUp}
            onWheel={handleWheel}
            onKeyDown={handleKeyDown}
          >
            <div className="master-bar-track">
              <div
                className="master-bar-fill"
                style={{ transform: `scaleX(${scaleX})` }}
              />
            </div>
            <div
              className="master-bar-thumb"
              style={{ left: `${visualPercent}%` }}
            />
          </div>

          <button
            type="button"
            className={`master-percent-readout ${master.muted ? "is-muted" : ""}`}
            aria-pressed={master.muted}
            title={master.muted ? t.masterUnmuteTitle : t.masterMuteTitle}
            onClick={() => onMasterMuteToggle(!master.muted)}
          >
            {master.muted ? "MUTE" : `${effectivePercent}%`}
          </button>
        </div>
      </footer>
    );
  },
);
