export type BackgroundMode = "duck" | "mute";
export type DisplayMode = "drawer" | "window";
export type Language = "ja" | "en";
export type ThemeId =
  | "dark-white"
  | "dark-red"
  | "dark-green"
  | "dark-pink"
  | "dark-blue"
  | "dark-yellow"
  | "light-black"
  | "light-red"
  | "light-green"
  | "light-pink"
  | "light-blue"
  | "light-yellow";

export interface OutputDeviceDto {
  deviceId: string;
  friendlyName: string;
  isDefault: boolean;
}

export interface MasterOutputDto {
  deviceId: string;
  friendlyName: string;
  /** Default output device master volume in integer % (from IAudioEndpointVolume). */
  volumePercent: number;
  muted: boolean;
  devices: OutputDeviceDto[];
}

export interface SessionItemDto {
  id: string;
  deviceId: string;
  instanceId: string;
  pid: number;
  exeName: string;
  displayName: string;
  deviceName: string;
  iconDataUrl: string | null;
  volumePercent: number;
  muted: boolean;
  /** Real-time peak level 0.0..1.0 from IAudioMeterInformation. */
  peak: number;
  isPlaying: boolean;
  isForeground: boolean;
  linked: boolean;
  mode: BackgroundMode;
  duckPercent: number;
  delayEnabled: boolean;
  delaySeconds: number;
  automationActive: boolean;
}

export interface HotkeyConfigDto {
  openPanel: string;
  togglePause: string;
}

export interface SettingsDto {
  language: Language;
  theme: ThemeId;
  displayMode: DisplayMode;
  alwaysOnTop: boolean;
  edgeHoverEnabled: boolean;
  fadeEnabled: boolean;
  fadeDurationMs: number;
  launchAtStartup: boolean;
  startupPromptDismissed: boolean;
  checkUpdatesOnStartup: boolean;
  paused: boolean;
  pauseUntilEpochMs: number | null;
  hotkeys: HotkeyConfigDto;
  appVersion: string;
}

export interface MixerSnapshotDto {
  master: MasterOutputDto;
  sessions: SessionItemDto[];
  settings: SettingsDto;
  nowEpochMs: number;
}

export interface SettingsPatchDto {
  language?: Language;
  theme?: ThemeId;
  displayMode?: DisplayMode;
  alwaysOnTop?: boolean;
  edgeHoverEnabled?: boolean;
  fadeEnabled?: boolean;
  fadeDurationMs?: number;
  launchAtStartup?: boolean;
  startupPromptDismissed?: boolean;
  checkUpdatesOnStartup?: boolean;
  hotkeyOpenPanel?: string;
  hotkeyTogglePause?: string;
}

export interface UpdateStatusDto {
  checking: boolean;
  availableVersion: string | null;
  releaseNotes: string | null;
  downloading: boolean;
  downloadedBytes: number;
  totalBytes: number | null;
  error: string | null;
  toastDismissedVersion: string | null;
  manualCheckUpToDate: boolean;
  manualCheckFailed: boolean;
}
