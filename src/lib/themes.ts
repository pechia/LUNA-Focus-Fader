import type { ThemeId } from "../types/audio";

export type ThemeBase = "dark" | "light";
export type ThemeAccent = "white" | "black" | "red" | "green" | "pink" | "blue" | "yellow";

export interface ThemeSwatch {
  id: ThemeId;
  base: ThemeBase;
  accent: ThemeAccent;
  /** Base surface color — left half of the split-circle swatch. */
  groundColor: string;
  /** Accent color — right half of the split-circle swatch. */
  accentColor: string;
  /** Subtle outer ring color so both dark and light swatches stay crisp. */
  dotBorderColor: string;
  isLight: boolean;
}

/**
 * 12 Base × Accent pair presets:
 * - Dark base (6): white, red, green, pink, blue, yellow (no dark+black)
 * - Light base (6): black, red, green, pink, blue, yellow (no light+white)
 * Displayed as left/right split-circle swatches in a 6×2 grid.
 */
export const THEME_SWATCHES: readonly ThemeSwatch[] = [
  // Dark base row
  { id: "dark-white", base: "dark", accent: "white", groundColor: "#101112", accentColor: "#f2f3f5", dotBorderColor: "rgba(255,255,255,0.18)", isLight: false },
  { id: "dark-red", base: "dark", accent: "red", groundColor: "#121011", accentColor: "#e58a7a", dotBorderColor: "rgba(255,255,255,0.18)", isLight: false },
  { id: "dark-green", base: "dark", accent: "green", groundColor: "#0e120f", accentColor: "#8fd0a0", dotBorderColor: "rgba(255,255,255,0.18)", isLight: false },
  { id: "dark-pink", base: "dark", accent: "pink", groundColor: "#131013", accentColor: "#efa8c8", dotBorderColor: "rgba(255,255,255,0.18)", isLight: false },
  { id: "dark-blue", base: "dark", accent: "blue", groundColor: "#0e1116", accentColor: "#97bdf0", dotBorderColor: "rgba(255,255,255,0.18)", isLight: false },
  { id: "dark-yellow", base: "dark", accent: "yellow", groundColor: "#12110d", accentColor: "#f0cd72", dotBorderColor: "rgba(255,255,255,0.18)", isLight: false },
  // Light base row
  { id: "light-black", base: "light", accent: "black", groundColor: "#e9ebee", accentColor: "#333338", dotBorderColor: "rgba(20,22,26,0.22)", isLight: true },
  { id: "light-red", base: "light", accent: "red", groundColor: "#eeeaeb", accentColor: "#c95448", dotBorderColor: "rgba(20,22,26,0.22)", isLight: true },
  { id: "light-green", base: "light", accent: "green", groundColor: "#e9eeeb", accentColor: "#358754", dotBorderColor: "rgba(20,22,26,0.22)", isLight: true },
  { id: "light-pink", base: "light", accent: "pink", groundColor: "#efeaf0", accentColor: "#c45688", dotBorderColor: "rgba(20,22,26,0.22)", isLight: true },
  { id: "light-blue", base: "light", accent: "blue", groundColor: "#e9edf3", accentColor: "#3b74c2", dotBorderColor: "rgba(20,22,26,0.22)", isLight: true },
  { id: "light-yellow", base: "light", accent: "yellow", groundColor: "#f0eee6", accentColor: "#b5851f", dotBorderColor: "rgba(20,22,26,0.22)", isLight: true },
] as const;

const LEGACY_THEME_MAP: Record<string, ThemeId> = {
  obsidian: "dark-white",
  black: "dark-white",
  dark: "dark-white",
  ivory: "light-black",
  white: "light-black",
  light: "light-black",
  crimson: "dark-red",
  red: "dark-red",
  emerald: "dark-green",
  green: "dark-green",
  rose: "dark-pink",
  pink: "dark-pink",
  cobalt: "dark-blue",
  blue: "dark-blue",
  amber: "dark-yellow",
  yellow: "dark-yellow",
};

export function isValidThemeId(value: string): value is ThemeId {
  return THEME_SWATCHES.some((t) => t.id === value);
}

export function normalizeThemeId(value?: string | null): ThemeId {
  if (!value) return "dark-white";
  const lower = value.trim().toLowerCase();
  if (isValidThemeId(lower)) return lower;
  return LEGACY_THEME_MAP[lower] ?? "dark-white";
}

export function applyThemeToDocument(theme: ThemeId | string): void {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", normalizeThemeId(theme));
  }
}
