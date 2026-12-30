import React, { useCallback, useEffect, useRef, useState } from "react";
import type { BackgroundMode, Language, SessionItemDto } from "../types/audio";
import {
  clampVolumePercent,
  pointerYToPercent,
  scalePeakToVu,
} from "../lib/format";
import { getStrings } from "../lib/i18n";
import { ModeDropdown } from "./ModeDropdown";

interface ChannelStripProps {
  language: Language;
  session: SessionItemDto;
  fadeDurationMs: number;
  onVolumeChange: (sessionId: string, volumePercent: number) => void;
  onMuteToggle: (sessionId: string, muted: boolean) => void;
  onLinkToggle: (exeName: string, linked: boolean) => void;
  onModeChange: (exeName: string, mode: BackgroundMode) => void;
  onDuckPercentChange: (exeName: string, duckPercent: number) => void;
  onDelayEnabledChange: (exeName: string, delayEnabled: boolean) => void;
  onDelaySecondsChange: (exeName: string, delaySeconds: number) => void;
}

/**
 * Mixer channel strip for a single live audio session.
 *
 * Continuity guarantee:
 * - Mounted with stable `key={session.id}` and wrapped in `React.memo`.
 * - Volume updates and VU meter peaks update CSS `transform` directly without
 *   recreating DOM nodes or restarting meter animations during fader dragging.
 */
export const ChannelStrip: React.FC<ChannelStripProps> = React.memo(function ChannelStrip({
  language,
  session,
  fadeDurationMs,
  onVolumeChange,
  onMuteToggle,
  onLinkToggle,
  onModeChange,
  onDuckPercentChange,
  onDelayEnabledChange,
  onDelaySecondsChange,
}) {
  const t = getStrings(language);
  const trackRef = useRef<HTMLDivElement>(null);
  const isDraggingRef = useRef(false);
  const dragHoldUntilRef = useRef(0);
  const [dragging, setDragging] = useState(false);
  const [dragPercent, setDragPercent] = useState<number | null>(null);
  const [editingVolume, setEditingVolume] = useState(false);
  const [volumeDraft, setVolumeDraft] = useState("");
  const volumeInputRef = useRef<HTMLInputElement>(null);
  const editStartedAtRef = useRef(0);
  const lastSentRef = useRef<number>(-1);

  const effectivePercent =
    (dragging || Date.now() < dragHoldUntilRef.current) && dragPercent !== null
      ? dragPercent
      : session.volumePercent;
  const visualPercent = !dragging && session.muted ? 0 : effectivePercent;
  const faderScale = Math.max(0, Math.min(1, visualPercent / 100));
  const vuScale = session.muted ? 0 : scalePeakToVu(session.peak);

  const commitPointer = useCallback(
    (clientY: number) => {
      const el = trackRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      if (rect.height <= 0) return;
      const pct = pointerYToPercent(clientY, rect.top, rect.height);
      setDragPercent(pct);
      if (pct !== lastSentRef.current) {
        lastSentRef.current = pct;
        onVolumeChange(session.id, pct);
      }
    },
    [onVolumeChange, session.id],
  );

  const handlePointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      isDraggingRef.current = true;
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Ignore if pointer capture is unsupported in synthetic test events.
      }
      setDragging(true);
      commitPointer(e.clientY);
    },
    [commitPointer],
  );

  const handlePointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!isDraggingRef.current) return;
      e.preventDefault();
      commitPointer(e.clientY);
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
      // Ignore release errors.
    }
    dragHoldUntilRef.current = Date.now() + 250;
    setDragging(false);
    lastSentRef.current = -1;
  }, []);

  const handleWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      e.preventDefault();
      const delta = e.deltaY < 0 ? 2 : -2;
      const base = session.muted ? 0 : effectivePercent;
      const next = clampVolumePercent(base + delta);
      onVolumeChange(session.id, next);
    },
    [effectivePercent, onVolumeChange, session.id, session.muted],
  );

  const handleFaderKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      let step = 0;
      if (e.key === "ArrowUp") step = e.shiftKey ? 5 : 1;
      else if (e.key === "ArrowDown") step = e.shiftKey ? -5 : -1;
      else if (e.key === "PageUp") step = 10;
      else if (e.key === "PageDown") step = -10;
      else if (e.key === "Home") {
        e.preventDefault();
        onVolumeChange(session.id, 100);
        return;
      } else if (e.key === "End") {
        e.preventDefault();
        onVolumeChange(session.id, 0);
        return;
      } else {
        return;
      }
      e.preventDefault();
      const base = session.muted ? 0 : effectivePercent;
      onVolumeChange(session.id, clampVolumePercent(base + step));
    },
    [effectivePercent, onVolumeChange, session.id, session.muted],
  );

  const handleSelectMode = useCallback(
    (mode: BackgroundMode) => onModeChange(session.exeName, mode),
    [onModeChange, session.exeName],
  );

  const handleDuckPercent = useCallback(
    (pct: number) => onDuckPercentChange(session.exeName, pct),
    [onDuckPercentChange, session.exeName],
  );

  const handleDelayEnabled = useCallback(
    (enabled: boolean) => onDelayEnabledChange(session.exeName, enabled),
    [onDelayEnabledChange, session.exeName],
  );

  const handleDelaySeconds = useCallback(
    (secs: number) => onDelaySecondsChange(session.exeName, secs),
    [onDelaySecondsChange, session.exeName],
  );

  useEffect(() => {
    if (!editingVolume) return;
    const focusAndSelect = () => {
      const el = volumeInputRef.current;
      if (el) {
        el.focus();
        el.select();
      }
    };
    focusAndSelect();
    const timer = window.setTimeout(focusAndSelect, 60);
    return () => window.clearTimeout(timer);
  }, [editingVolume]);

  const startVolumeEdit = useCallback(() => {
    editStartedAtRef.current = Date.now();
    setVolumeDraft(String(visualPercent));
    setEditingVolume(true);
  }, [visualPercent]);

  const commitVolumeEdit = useCallback(() => {
    setEditingVolume(false);
    const cleaned = volumeDraft.replace(/[^0-9]/g, "");
    if (cleaned.length === 0) return;
    const parsed = clampVolumePercent(Number(cleaned));
    onVolumeChange(session.id, parsed);
  }, [onVolumeChange, session.id, volumeDraft]);

  const handleVolumeBlur = useCallback(() => {
    // Ignore transient blur while Win32 WS_EX_NOACTIVATE is transitioning to focusable.
    if (Date.now() - editStartedAtRef.current < 180) {
      return;
    }
    commitVolumeEdit();
  }, [commitVolumeEdit]);

  const cancelVolumeEdit = useCallback(() => {
    setEditingVolume(false);
  }, []);

  const initialChar = (session.displayName || session.exeName || "?").charAt(0);

  return (
    <article
      className={`channel-strip ${session.isForeground ? "is-foreground" : ""} ${
        session.automationActive ? "is-automated" : ""
      }`}
      data-session-id={session.id}
    >
      <div className="strip-app-header">
        <div
          className="app-icon-frame"
          title={`${session.displayName} (${session.exeName})\n${session.deviceName}`}
        >
          {session.iconDataUrl ? (
            <img
              className="app-icon-img"
              src={session.iconDataUrl}
              alt=""
              draggable={false}
            />
          ) : (
            <span className="app-icon-fallback">{initialChar}</span>
          )}
          <span
            className={`playing-pip ${session.isPlaying && !session.muted ? "is-on" : ""}`}
            aria-hidden="true"
          />
        </div>
        <span className="strip-app-name" title={`${session.displayName} (${session.exeName})`}>
          {session.displayName}
        </span>
      </div>

      {/* Per-app LINK switch (replaces separate exception list) */}
      <button
        type="button"
        className={`link-toggle ${session.linked ? "is-linked" : ""}`}
        aria-pressed={session.linked}
        onClick={() => onLinkToggle(session.exeName, !session.linked)}
      >
        <span className="link-led" aria-hidden="true" />
        <span>LINK</span>
      </button>

      {/* Vertical Fader + Real-time Segmented VU Sound Bar */}
      <div className="fader-well">
        <div
          className={`vu-meter-track ${session.muted ? "is-muted" : ""}`}
          aria-hidden="true"
        >
          <div className="vu-meter-bg-segments" />
          <div
            className="vu-meter-fill"
            style={{ transform: `scaleY(${vuScale})` }}
          />
          <div className="vu-meter-slits" />
        </div>

        <div
          ref={trackRef}
          className={`fader-hit-area ${dragging ? "is-dragging" : ""} ${
            session.muted ? "is-muted" : ""
          }`}
          style={{ "--fader-dur": `${fadeDurationMs}ms` } as React.CSSProperties}
          role="slider"
          tabIndex={0}
          aria-label={t.volumeAria(session.displayName)}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={effectivePercent}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onWheel={handleWheel}
          onKeyDown={handleFaderKeyDown}
        >
          <div className="fader-rail">
            <div
              className="fader-fill"
              style={{ transform: `scaleY(${faderScale})` }}
            />
          </div>
          <div
            className="fader-thumb"
            style={{ bottom: `${visualPercent}%` }}
          />
        </div>
      </div>

      {/* Fixed-width live volume percentage readout (click to type 0-100%) + live mute button */}
      <div className="readout-mute-row">
        {editingVolume ? (
          <input
            ref={volumeInputRef}
            type="text"
            inputMode="numeric"
            maxLength={3}
            className="volume-readout volume-readout-input is-visible"
            value={volumeDraft}
            aria-label={t.volumeInputAria(session.displayName)}
            onChange={(e) => {
              const digits = e.target.value.replace(/[^0-9]/g, "").slice(0, 3);
              setVolumeDraft(digits);
            }}
            onBlur={handleVolumeBlur}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                e.stopPropagation();
                commitVolumeEdit();
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                cancelVolumeEdit();
              }
            }}
          />
        ) : (
          <button
            type="button"
            className={`volume-readout is-visible ${dragging ? "is-dragging" : ""} ${
              session.muted ? "is-muted" : ""
            }`}
            title={t.volumeInputTitle}
            aria-label={t.volumeInputAria(session.displayName)}
            onClick={startVolumeEdit}
          >
            {`${visualPercent}%`}
          </button>
        )}
        <button
          type="button"
          className={`mute-toggle-btn ${session.muted ? "is-muted" : ""}`}
          aria-pressed={session.muted}
          aria-label={session.muted ? t.unmuteAria(session.displayName) : t.muteAria(session.displayName)}
          title={session.muted ? t.unmuteTitle : t.muteTitle}
          onClick={() => onMuteToggle(session.id, !session.muted)}
        >
          {session.muted ? (
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M2.5 6.2H5.2L8.8 3.2V12.8L5.2 9.8H2.5V6.2Z"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinejoin="round"
              />
              <path
                d="M11.2 6L14.2 10M14.2 6L11.2 10"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
              />
            </svg>
          ) : (
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M2.5 6.2H5.2L8.8 3.2V12.8L5.2 9.8H2.5V6.2Z"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinejoin="round"
              />
              <path
                d="M11.3 5.8C12.2 6.6 12.2 9.4 11.3 10.2"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
              />
            </svg>
          )}
        </button>
      </div>

      {/* Background behavior pill (DUCK / MUTE + optional delay badge) */}
      <ModeDropdown
        language={language}
        mode={session.mode}
        duckPercent={session.duckPercent}
        delayEnabled={session.delayEnabled}
        delaySeconds={session.delaySeconds}
        linked={session.linked}
        onSelectMode={handleSelectMode}
        onChangeDuckPercent={handleDuckPercent}
        onToggleDelayEnabled={handleDelayEnabled}
        onChangeDelaySeconds={handleDelaySeconds}
      />
    </article>
  );
});
