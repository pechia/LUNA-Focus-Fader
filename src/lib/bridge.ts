import type {
  BackgroundMode,
  MixerSnapshotDto,
  SettingsDto,
  SettingsPatchDto,
  UpdateStatusDto,
} from "../types/audio";
import { clampDelaySeconds, clampVolumePercent, stepDuckPercent } from "./format";
import { normalizeThemeId } from "./themes";

export interface FocusFaderBridge {
  isTauri: boolean;
  getSnapshot(): Promise<MixerSnapshotDto>;
  setSessionVolume(sessionId: string, volumePercent: number): Promise<void>;
  setSessionMute(sessionId: string, muted: boolean): Promise<void>;
  setMasterVolume(volumePercent: number): Promise<void>;
  setMasterMute(muted: boolean): Promise<void>;
  setDefaultOutputDevice(deviceId: string): Promise<MixerSnapshotDto>;
  setAppLink(exeName: string, linked: boolean): Promise<SettingsDto>;
  setAppMode(exeName: string, mode: BackgroundMode): Promise<SettingsDto>;
  setAppDuckPercent(exeName: string, duckPercent: number): Promise<SettingsDto>;
  setAppDelayEnabled(exeName: string, delayEnabled: boolean): Promise<SettingsDto>;
  setAppDelaySeconds(exeName: string, delaySeconds: number): Promise<SettingsDto>;
  setPauseState(paused: boolean, durationMinutes: number | null): Promise<SettingsDto>;
  updateSettings(patch: SettingsPatchDto): Promise<SettingsDto>;
  toggleDisplayMode(): Promise<SettingsDto>;
  openSettings(): Promise<void>;
  hidePanel(): Promise<void>;
  closeSettings(): Promise<void>;
  setPanelFocusable(focusable: boolean): Promise<void>;
  getUpdateStatus(): Promise<UpdateStatusDto>;
  checkForUpdates(): Promise<UpdateStatusDto>;
  installUpdate(): Promise<void>;
  dismissUpdateToast(version: string): Promise<UpdateStatusDto>;
  subscribeSnapshot(cb: (snapshot: MixerSnapshotDto) => void): Promise<() => void>;
  subscribeSettings(cb: (settings: SettingsDto) => void): Promise<() => void>;
  subscribeUpdateStatus(cb: (status: UpdateStatusDto) => void): Promise<() => void>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriEnvironment(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__ !== "undefined";
}

function createTauriBridge(): FocusFaderBridge {
  return {
    isTauri: true,
    async getSnapshot() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<MixerSnapshotDto>("get_snapshot");
    },
    async setSessionVolume(sessionId, volumePercent) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_session_volume", { sessionId, volumePercent });
    },
    async setSessionMute(sessionId, muted) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_session_mute", { sessionId, muted });
    },
    async setMasterVolume(volumePercent) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_master_volume", { volumePercent });
    },
    async setMasterMute(muted) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_master_mute", { muted });
    },
    async setDefaultOutputDevice(deviceId) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<MixerSnapshotDto>("set_default_output_device", { deviceId });
    },
    async setAppLink(exeName, linked) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("set_app_link", { exeName, linked });
    },
    async setAppMode(exeName, mode) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("set_app_mode", { exeName, mode });
    },
    async setAppDuckPercent(exeName, duckPercent) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("set_app_duck_percent", { exeName, duckPercent });
    },
    async setAppDelayEnabled(exeName, delayEnabled) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("set_app_delay_enabled", { exeName, delayEnabled });
    },
    async setAppDelaySeconds(exeName, delaySeconds) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("set_app_delay_seconds", { exeName, delaySeconds });
    },
    async setPauseState(paused, durationMinutes) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("set_pause_state", { paused, durationMinutes });
    },
    async updateSettings(patch) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("update_settings", { patch });
    },
    async toggleDisplayMode() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<SettingsDto>("toggle_display_mode");
    },
    async openSettings() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("open_settings");
    },
    async hidePanel() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("hide_panel");
    },
    async closeSettings() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("close_settings");
    },
    async setPanelFocusable(focusable) {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_panel_focusable", { focusable });
    },
    async getUpdateStatus() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<UpdateStatusDto>("get_update_status");
    },
    async checkForUpdates() {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<UpdateStatusDto>("check_for_updates");
    },
    async installUpdate() {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("install_update");
    },
    async dismissUpdateToast(version) {
      const { invoke } = await import("@tauri-apps/api/core");
      return invoke<UpdateStatusDto>("dismiss_update_toast", { version });
    },
    async subscribeSnapshot(cb) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<MixerSnapshotDto>("mixer:snapshot", (e) => cb(e.payload));
    },
    async subscribeSettings(cb) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<SettingsDto>("settings:updated", (e) => cb(e.payload));
    },
    async subscribeUpdateStatus(cb) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<UpdateStatusDto>("updater:status", (e) => cb(e.payload));
    },
  };
}

/**
 * Interactive browser preview bridge when running `npm run dev` without Tauri shell.
 * Keeps realistic VU meter motion and full UI interactivity for fast visual checks.
 */
export function createBrowserDemoBridge(): FocusFaderBridge {
  const snapshotListeners = new Set<(snap: MixerSnapshotDto) => void>();
  const settingsListeners = new Set<(s: SettingsDto) => void>();
  const updateListeners = new Set<(status: UpdateStatusDto) => void>();
  let updateState: UpdateStatusDto = {
    checking: false,
    availableVersion: null,
    releaseNotes: null,
    downloading: false,
    downloadedBytes: 0,
    totalBytes: null,
    error: null,
    toastDismissedVersion: null,
    manualCheckUpToDate: false,
    manualCheckFailed: false,
  };
  const urlTheme =
    typeof window !== "undefined"
      ? new URLSearchParams(window.location.search).get("theme")
      : null;
  const initialTheme = normalizeThemeId(urlTheme);

  let state: MixerSnapshotDto = {
    master: {
      deviceId: "demo-sonar-gaming",
      friendlyName: "SteelSeries Sonar - Gaming",
      volumePercent: 74,
      muted: false,
      devices: [
        {
          deviceId: "demo-sonar-gaming",
          friendlyName: "SteelSeries Sonar - Gaming",
          isDefault: true,
        },
        {
          deviceId: "demo-speakers",
          friendlyName: "Speakers (Realtek Audio)",
          isDefault: false,
        },
      ],
    },
    sessions: [
      {
        id: "demo-ff14",
        deviceId: "demo-sonar-gaming",
        instanceId: "inst-ff14",
        pid: 4101,
        exeName: "ffxiv_dx11.exe",
        displayName: "FINAL FANTASY XIV",
        deviceName: "SteelSeries Sonar - Gaming",
        iconDataUrl: null,
        volumePercent: 84,
        muted: false,
        peak: 0.52,
        isPlaying: true,
        isForeground: true,
        linked: true,
        mode: "duck",
        duckPercent: 20,
        delayEnabled: false,
        delaySeconds: 0,
        automationActive: false,
      },
      {
        id: "demo-manosaba",
        deviceId: "demo-sonar-gaming",
        instanceId: "inst-manosaba",
        pid: 4102,
        exeName: "manosaba.exe",
        displayName: "Manosaba",
        deviceName: "SteelSeries Sonar - Gaming",
        iconDataUrl: null,
        volumePercent: 72,
        muted: false,
        peak: 0.34,
        isPlaying: true,
        isForeground: false,
        linked: true,
        mode: "mute",
        duckPercent: 20,
        delayEnabled: false,
        delaySeconds: 0,
        automationActive: true,
      },
      {
        id: "demo-discord",
        deviceId: "demo-sonar-chat",
        instanceId: "inst-discord",
        pid: 4103,
        exeName: "discord.exe",
        displayName: "Discord",
        deviceName: "SteelSeries Sonar - Chat",
        iconDataUrl: null,
        volumePercent: 90,
        muted: false,
        peak: 0.24,
        isPlaying: true,
        isForeground: false,
        linked: false,
        mode: "duck",
        duckPercent: 20,
        delayEnabled: false,
        delaySeconds: 0,
        automationActive: false,
      },
      {
        id: "demo-spotify",
        deviceId: "demo-sonar-media",
        instanceId: "inst-spotify",
        pid: 4104,
        exeName: "spotify.exe",
        displayName: "Spotify",
        deviceName: "SteelSeries Sonar - Media",
        iconDataUrl: null,
        volumePercent: 56,
        muted: false,
        peak: 0.44,
        isPlaying: true,
        isForeground: false,
        linked: false,
        mode: "duck",
        duckPercent: 20,
        delayEnabled: false,
        delaySeconds: 0,
        automationActive: false,
      },
    ],
    settings: {
      language: "ja",
      theme: initialTheme,
      displayMode: "drawer",
      alwaysOnTop: false,
      edgeHoverEnabled: false,
      fadeEnabled: true,
      fadeDurationMs: 500,
      launchAtStartup: false,
      startupPromptDismissed: false,
      checkUpdatesOnStartup: true,
      paused: false,
      pauseUntilEpochMs: null,
      hotkeys: {
        openPanel: "",
        togglePause: "",
      },
      appVersion: "1.1.1",
    },
    nowEpochMs: Date.now(),
  };

  const emitAll = () => {
    state = { ...state, nowEpochMs: Date.now() };
    for (const cb of snapshotListeners) cb(state);
  };
  const emitSettings = () => {
    for (const cb of settingsListeners) cb(state.settings);
    emitAll();
  };

  let timer: ReturnType<typeof setInterval> | null = null;
  const ensureMeterTimer = () => {
    if (timer || typeof setInterval === "undefined") return;
    let phase = 0;
    timer = setInterval(() => {
      phase += 0.22;
      state = {
        ...state,
        nowEpochMs: Date.now(),
        sessions: state.sessions.map((s, idx) => {
          if (s.muted || !s.isPlaying) return { ...s, peak: 0 };
          const scale = s.volumePercent / 100;
          const wave = 0.28 + 0.36 * Math.abs(Math.sin(phase + idx * 1.15));
          return { ...s, peak: Math.min(1, wave * scale) };
        }),
      };
      for (const cb of snapshotListeners) cb(state);
    }, 90);
  };

  return {
    isTauri: false,
    async getSnapshot() {
      return state;
    },
    async setSessionVolume(sessionId, volumePercent) {
      const clamped = clampVolumePercent(volumePercent);
      state = {
        ...state,
        sessions: state.sessions.map((s) =>
          s.id === sessionId
            ? {
                ...s,
                volumePercent: clamped,
                muted: clamped > 0 ? false : s.muted,
                automationActive: false,
              }
            : s,
        ),
      };
      emitAll();
    },
    async setSessionMute(sessionId, muted) {
      state = {
        ...state,
        sessions: state.sessions.map((s) =>
          s.id === sessionId ? { ...s, muted, automationActive: false } : s,
        ),
      };
      emitAll();
    },
    async setMasterVolume(volumePercent) {
      const clamped = clampVolumePercent(volumePercent);
      state = {
        ...state,
        master: { ...state.master, volumePercent: clamped },
      };
      emitAll();
    },
    async setMasterMute(muted) {
      state = {
        ...state,
        master: { ...state.master, muted },
      };
      emitAll();
    },
    async setDefaultOutputDevice(deviceId) {
      const target = state.master.devices.find((d) => d.deviceId === deviceId);
      if (target) {
        state = {
          ...state,
          master: {
            ...state.master,
            deviceId: target.deviceId,
            friendlyName: target.friendlyName,
            devices: state.master.devices.map((d) => ({
              ...d,
              isDefault: d.deviceId === deviceId,
            })),
          },
        };
        emitAll();
      }
      return state;
    },
    async setAppLink(exeName, linked) {
      state = {
        ...state,
        sessions: state.sessions.map((s) => (s.exeName === exeName ? { ...s, linked } : s)),
      };
      emitSettings();
      return state.settings;
    },
    async setAppMode(exeName, mode) {
      // Per spec: switching background mode never changes current live mute or volume.
      state = {
        ...state,
        sessions: state.sessions.map((s) => (s.exeName === exeName ? { ...s, mode } : s)),
      };
      emitSettings();
      return state.settings;
    },
    async setAppDuckPercent(exeName, duckPercent) {
      const snapped = stepDuckPercent(duckPercent, 0);
      state = {
        ...state,
        sessions: state.sessions.map((s) =>
          s.exeName === exeName ? { ...s, duckPercent: snapped } : s,
        ),
      };
      emitSettings();
      return state.settings;
    },
    async setAppDelayEnabled(exeName, delayEnabled) {
      state = {
        ...state,
        sessions: state.sessions.map((s) =>
          s.exeName === exeName ? { ...s, delayEnabled } : s,
        ),
      };
      emitSettings();
      return state.settings;
    },
    async setAppDelaySeconds(exeName, delaySeconds) {
      const clamped = clampDelaySeconds(delaySeconds);
      state = {
        ...state,
        sessions: state.sessions.map((s) =>
          s.exeName === exeName ? { ...s, delaySeconds: clamped } : s,
        ),
      };
      emitSettings();
      return state.settings;
    },
    async setPauseState(paused, durationMinutes) {
      state = {
        ...state,
        settings: {
          ...state.settings,
          paused,
          pauseUntilEpochMs:
            paused && durationMinutes !== null ? Date.now() + durationMinutes * 60_000 : null,
        },
      };
      emitSettings();
      return state.settings;
    },
    async updateSettings(patch) {
      state = {
        ...state,
        settings: {
          ...state.settings,
          language: patch.language ?? state.settings.language,
          theme: patch.theme ?? state.settings.theme,
          displayMode: patch.displayMode ?? state.settings.displayMode,
          alwaysOnTop: patch.alwaysOnTop ?? state.settings.alwaysOnTop,
          edgeHoverEnabled: patch.edgeHoverEnabled ?? state.settings.edgeHoverEnabled,
          fadeEnabled: patch.fadeEnabled ?? state.settings.fadeEnabled,
          fadeDurationMs: patch.fadeDurationMs ?? state.settings.fadeDurationMs,
          launchAtStartup: patch.launchAtStartup ?? state.settings.launchAtStartup,
          startupPromptDismissed:
            patch.startupPromptDismissed ?? state.settings.startupPromptDismissed,
          checkUpdatesOnStartup:
            patch.checkUpdatesOnStartup ?? state.settings.checkUpdatesOnStartup,
          hotkeys: {
            openPanel: patch.hotkeyOpenPanel ?? state.settings.hotkeys.openPanel,
            togglePause: patch.hotkeyTogglePause ?? state.settings.hotkeys.togglePause,
          },
        },
      };
      emitSettings();
      return state.settings;
    },
    async toggleDisplayMode() {
      const next = state.settings.displayMode === "drawer" ? "window" : "drawer";
      return this.updateSettings({ displayMode: next });
    },
    async openSettings() {
      // Handled inline in App.tsx when running in browser preview mode.
    },
    async hidePanel() {},
    async closeSettings() {},
    async setPanelFocusable() {},
    async getUpdateStatus() {
      return updateState;
    },
    async checkForUpdates() {
      updateState = { ...updateState, checking: false, manualCheckUpToDate: true, error: null };
      for (const cb of updateListeners) cb(updateState);
      return updateState;
    },
    async installUpdate() {},
    async dismissUpdateToast(version) {
      updateState = { ...updateState, toastDismissedVersion: version };
      for (const cb of updateListeners) cb(updateState);
      return updateState;
    },
    async subscribeSnapshot(cb) {
      snapshotListeners.add(cb);
      ensureMeterTimer();
      return () => {
        snapshotListeners.delete(cb);
        if (snapshotListeners.size === 0 && timer) {
          clearInterval(timer);
          timer = null;
        }
      };
    },
    async subscribeSettings(cb) {
      settingsListeners.add(cb);
      return () => {
        settingsListeners.delete(cb);
      };
    },
    async subscribeUpdateStatus(cb) {
      updateListeners.add(cb);
      return () => {
        updateListeners.delete(cb);
      };
    },
  };
}

let cachedBridge: FocusFaderBridge | null = null;

export function getBridge(): FocusFaderBridge {
  if (!cachedBridge) {
    cachedBridge = isTauriEnvironment() ? createTauriBridge() : createBrowserDemoBridge();
  }
  return cachedBridge;
}
