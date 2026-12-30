import {
  clampVolumePercent,
  formatChannelReadout,
  formatModePillLabel,
  formatPauseRemaining,
  pointerYToPercent,
  scalePeakToVu,
  stepDuckPercent,
} from "../format";
import { formatCapturedHotkey, formatHotkeyDisplay } from "../hotkey";
import { isValidThemeId, normalizeThemeId, THEME_SWATCHES } from "../themes";
import { createBrowserDemoBridge } from "../bridge";

// Compatible with both `bun test` (cloud/offline) and `vitest run` (`npm test` on Windows)
declare function describe(name: string, fn: () => void): void;
declare function it(name: string, fn: () => void | Promise<void>): void;
declare function expect(actual: unknown): {
  toBe(expected: unknown): void;
  toEqual(expected: unknown): void;
  toHaveLength(len: number): void;
  toBeNull(): void;
  toBeGreaterThan(n: number): void;
};

describe("format utilities", () => {
  it("clamps volume percentages cleanly to 0..100", () => {
    expect(clampVolumePercent(-10)).toBe(0);
    expect(clampVolumePercent(42.6)).toBe(43);
    expect(clampVolumePercent(120)).toBe(100);
    expect(clampVolumePercent(Number.NaN)).toBe(0);
  });

  it("steps DUCK target in 5% increments clamped to 0..95%", () => {
    expect(stepDuckPercent(20, -1)).toBe(15);
    expect(stepDuckPercent(20, 1)).toBe(25);
    expect(stepDuckPercent(0, -1)).toBe(0);
    expect(stepDuckPercent(95, 1)).toBe(95);
    expect(stepDuckPercent(22, 0)).toBe(20);
  });

  it("maps vertical pointer coordinates inside fader track accurately", () => {
    // Top of 200px track (y=100) = 100%, middle (y=200) = 50%, bottom (y=300) = 0%
    expect(pointerYToPercent(100, 100, 200)).toBe(100);
    expect(pointerYToPercent(200, 100, 200)).toBe(50);
    expect(pointerYToPercent(300, 100, 200)).toBe(0);
    expect(pointerYToPercent(50, 100, 200)).toBe(100);
    expect(pointerYToPercent(350, 100, 200)).toBe(0);
  });

  it("formats fixed-width channel readout and mode labels", () => {
    expect(formatChannelReadout(80, false)).toBe("80%");
    expect(formatChannelReadout(80, true)).toBe("MUTE");
    expect(formatModePillLabel("duck")).toBe("DUCK");
    expect(formatModePillLabel("mute")).toBe("MUTE");
  });

  it("formats timed pause countdowns cleanly", () => {
    const now = 1_700_000_000_000;
    expect(formatPauseRemaining(null, now)).toBeNull();
    expect(formatPauseRemaining(now - 1000, now)).toBeNull();
    expect(formatPauseRemaining(now + 30 * 60_000, now)).toBe("30m");
    expect(formatPauseRemaining(now + 60 * 60_000, now)).toBe("1h");
    expect(formatPauseRemaining(now + 75 * 60_000, now)).toBe("1h 15m");
  });

  it("maps linear Core Audio peak values onto a perceptual dB VU scale", () => {
    expect(scalePeakToVu(0)).toBe(0);
    expect(scalePeakToVu(0.0004)).toBe(0);
    // Quiet YouTube (-40.8 dB, linear 0.0091) should be clearly visible (~0.16)
    expect(scalePeakToVu(0.0091)).toBeGreaterThan(0.12);
    // Mid-level game/voice (-22 dB, linear 0.078) should reach mid-bar (~0.57)
    expect(scalePeakToVu(0.078)).toBeGreaterThan(0.5);
    // Loud peak (-3 dB, linear 0.71+) saturates near top
    expect(scalePeakToVu(0.75)).toBe(1);
  });
});

describe("hotkey capture formatting", () => {
  it("ignores modifier-only keypresses and unmodified alphanumeric keys", () => {
    expect(
      formatCapturedHotkey({
        key: "Control",
        code: "ControlLeft",
        ctrlKey: true,
        altKey: false,
        shiftKey: false,
        metaKey: false,
      }),
    ).toBeNull();

    expect(
      formatCapturedHotkey({
        key: "a",
        code: "KeyA",
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
      }),
    ).toBeNull();
  });

  it("captures modifier combinations and Stream Deck F13-F24 keys", () => {
    expect(
      formatCapturedHotkey({
        key: "f",
        code: "KeyF",
        ctrlKey: true,
        altKey: true,
        shiftKey: false,
        metaKey: false,
      }),
    ).toBe("Ctrl+Alt+F");

    expect(
      formatCapturedHotkey({
        key: "F15",
        code: "F15",
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        metaKey: false,
      }),
    ).toBe("F15");

    expect(formatHotkeyDisplay("")).toBe("Not set");
    expect(formatHotkeyDisplay("Alt+Shift+P")).toBe("Alt+Shift+P");
  });
});

describe("themes specification", () => {
  it("defines 12 base x accent pair presets without same-color pairs and migrates legacy ids", () => {
    expect(THEME_SWATCHES).toHaveLength(12);
    const ids = THEME_SWATCHES.map((t) => t.id);
    expect(ids).toEqual([
      "dark-white",
      "dark-red",
      "dark-green",
      "dark-pink",
      "dark-blue",
      "dark-yellow",
      "light-black",
      "light-red",
      "light-green",
      "light-pink",
      "light-blue",
      "light-yellow",
    ]);
    expect(isValidThemeId("light-blue")).toBe(true);
    expect(isValidThemeId("dark-black")).toBe(false);
    expect(isValidThemeId("light-white")).toBe(false);
    expect(normalizeThemeId("obsidian")).toBe("dark-white");
    expect(normalizeThemeId("ivory")).toBe("light-black");
    expect(normalizeThemeId("cobalt")).toBe("dark-blue");
  });
});

describe("bridge state invariants (separation of live mute & background mode)", () => {
  it("changing background mode never alters live mute or volume", async () => {
    const bridge = createBrowserDemoBridge();
    const before = await bridge.getSnapshot();
    const ff14Before = before.sessions.find((s) => s.exeName === "ffxiv_dx11.exe")!;
    expect(ff14Before.muted).toBe(false);
    expect(ff14Before.volumePercent).toBe(84);

    await bridge.setAppMode("ffxiv_dx11.exe", "mute");
    const after = await bridge.getSnapshot();
    const ff14After = after.sessions.find((s) => s.exeName === "ffxiv_dx11.exe")!;
    expect(ff14After.mode).toBe("mute");
    expect(ff14After.muted).toBe(false);
    expect(ff14After.volumePercent).toBe(84);
  });

  it("supports timed pause and manual volume/mute adjustments independently", async () => {
    const bridge = createBrowserDemoBridge();
    const paused = await bridge.setPauseState(true, 30);
    expect(paused.paused).toBe(true);
    expect(paused.pauseUntilEpochMs).toBeGreaterThan(Date.now());

    await bridge.setSessionVolume("demo-ff14", 65);
    await bridge.setSessionMute("demo-ff14", true);
    const snap = await bridge.getSnapshot();
    const ff14 = snap.sessions.find((s) => s.id === "demo-ff14")!;
    expect(ff14.volumePercent).toBe(65);
    expect(ff14.muted).toBe(true);
    // Master output device volume reported in integer % units
    expect(snap.master.volumePercent).toBe(74);

    // Raising volume above 0% while muted immediately unmutes and clears automationActive
    await bridge.setSessionVolume("demo-ff14", 40);
    const afterUnmute = await bridge.getSnapshot();
    const ff14After = afterUnmute.sessions.find((s) => s.id === "demo-ff14")!;
    expect(ff14After.volumePercent).toBe(40);
    expect(ff14After.muted).toBe(false);
    expect(ff14After.automationActive).toBe(false);
  });

  it("defaults checkUpdatesOnStartup to true and supports manual check & toast dismissal", async () => {
    const bridge = createBrowserDemoBridge();
    const snap = await bridge.getSnapshot();
    expect(snap.settings.checkUpdatesOnStartup).toBe(true);
    expect(snap.settings.appVersion).toBe("1.1.0");

    const updated = await bridge.updateSettings({ checkUpdatesOnStartup: false });
    expect(updated.checkUpdatesOnStartup).toBe(false);

    const status = await bridge.checkForUpdates();
    expect(status.checking).toBe(false);
    expect(status.error).toBeNull();
    expect(status.manualCheckUpToDate).toBe(true);

    const dismissed = await bridge.dismissUpdateToast("1.2.0");
    expect(dismissed.toastDismissedVersion).toBe("1.2.0");
  });
});
