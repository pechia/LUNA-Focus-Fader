import type { BackgroundMode } from "../types/audio";

export const DUCK_STEP = 5;
export const DUCK_MIN = 0;
export const DUCK_MAX = 95;
export const DELAY_MIN = 0;
export const DELAY_MAX = 300;

export function clampDelaySeconds(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(DELAY_MIN, Math.min(DELAY_MAX, Math.round(value)));
}

export function clampVolumePercent(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(100, Math.round(value)));
}

/**
 * Steps duck target percentage in 5% increments within [0, 95].
 */
export function stepDuckPercent(current: number, deltaSteps: number): number {
  const snapped = Math.round(current / DUCK_STEP) * DUCK_STEP;
  const next = snapped + deltaSteps * DUCK_STEP;
  return Math.max(DUCK_MIN, Math.min(DUCK_MAX, next));
}

/**
 * Converts a pointer Y coordinate inside a vertical fader track rect into 0..100%.
 * Top of track = 100%, bottom of track = 0%.
 */
export function pointerYToPercent(clientY: number, trackTop: number, trackHeight: number): number {
  if (trackHeight <= 0) return 0;
  const ratio = 1 - (clientY - trackTop) / trackHeight;
  return clampVolumePercent(ratio * 100);
}

/**
 * Formats volume numeric display inside its fixed-width badge.
 * Switches cleanly to "MUTE" when muted without shifting layout.
 */
export function formatChannelReadout(volumePercent: number, muted: boolean): string {
  if (muted) return "MUTE";
  return `${clampVolumePercent(volumePercent)}%`;
}

export function formatModePillLabel(mode: BackgroundMode): string {
  switch (mode) {
    case "mute":
      return "MUTE";
    case "duck":
    default:
      return "DUCK";
  }
}

/**
 * Formats remaining timed-pause duration compactly (e.g. "29m", "1h 00m", "<1m").
 */
export function formatPauseRemaining(
  pauseUntilEpochMs: number | null,
  nowEpochMs: number,
): string | null {
  if (pauseUntilEpochMs === null) return null;
  const diffMs = pauseUntilEpochMs - nowEpochMs;
  if (diffMs <= 0) return null;
  const totalMins = Math.ceil(diffMs / 60_000);
  if (totalMins < 1) return "<1m";
  if (totalMins < 60) return `${totalMins}m`;
  const hrs = Math.floor(totalMins / 60);
  const remMins = totalMins % 60;
  return remMins === 0 ? `${hrs}h` : `${hrs}h ${remMins}m`;
}

/**
 * Maps a linear WASAPI `IAudioMeterInformation::GetPeakValue()` reading (0..1)
 * to a perceptually balanced VU meter bar height (0..1) using a logarithmic dB curve.
 *
 * WASAPI session peak values are post-fader and desktop apps (browsers, games, voice)
 * typically sit around -45 dB to -15 dB (linear 0.005..0.18). Mapping [-54 dB .. -6 dB]
 * with a mild perceptual lift (gamma 0.82) aligns visual bar height with perceived loudness.
 */
export function scalePeakToVu(linearPeak: number): number {
  if (!Number.isFinite(linearPeak) || linearPeak <= 0.0003) return 0;
  const clamped = Math.min(1, linearPeak);
  const db = 20 * Math.log10(clamped);
  const minDb = -54;
  const maxDb = -6;
  const norm = Math.max(0, Math.min(1, (db - minDb) / (maxDb - minDb)));
  return Math.pow(norm, 0.82);
}
