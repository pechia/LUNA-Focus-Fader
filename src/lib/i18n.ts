import type { Language } from "../types/audio";

export interface UiStrings {
  // App shell / loading / empty state
  loading: string;
  initFailed: string;
  loadTimeout: string;
  reload: string;
  mixerAriaLabel: string;
  noSessionsTitle: string;
  noSessionsSub: string;

  // Header
  automationStateAria: string;
  pinOnTitle: string;
  pinOffTitle: string;
  pinAria: string;
  settingsTitle: string;
  settingsAria: string;

  // ChannelStrip
  volumeAria: (appName: string) => string;
  volumeInputTitle: string;
  volumeInputAria: (appName: string) => string;
  muteTitle: string;
  unmuteTitle: string;
  muteAria: (appName: string) => string;
  unmuteAria: (appName: string) => string;

  // ModeDropdown
  backgroundBehaviorAria: string;
  duckToLabel: string;
  decreaseDuckAria: string;
  increaseDuckAria: string;
  delayLabel: string;
  delayTitle: string;
  delayToggleAria: string;
  decreaseDelayAria: string;
  increaseDelayAria: string;
  delayInputAria: string;
  delayPillSuffix: (secs: number) => string;

  // MasterOutputBar
  defaultOutputAria: string;
  switchOutputAria: string;
  switchOutputTitle: (deviceName: string) => string;
  outputDevicesAria: string;
  masterVolumeAria: string;
  masterMuteTitle: string;
  masterUnmuteTitle: string;

  // SettingsView
  settingsHeading: string;
  closeLabel: string;
  closeSettingsAria: string;
  languageLabel: string;
  languageDesc: string;
  themeLabel: string;
  themeDesc: string;
  alwaysOnTopLabel: string;
  alwaysOnTopDesc: string;
  hotkeyOpenLabel: string;
  hotkeyOpenDesc: string;
  hotkeyPauseLabel: string;
  hotkeyPauseDesc: string;
  hotkeyNotSet: string;
  hotkeyPressKeys: string;
  hotkeyClearOpenAria: string;
  hotkeyClearPauseAria: string;
  volumeFadeLabel: string;
  volumeFadeDesc: string;
  launchAtStartupLabel: string;
  launchAtStartupDesc: string;
  checkUpdatesOnStartupLabel: string;
  checkUpdatesOnStartupDesc: string;
  manualUpdateLabel: string;
  manualUpdateDesc: string;
  checkNowBtn: string;
  checkingBtn: string;
  updateUpToDate: string;
  updateCheckFailed: string;
  updateAvailableBadge: (version: string) => string;
  updateNowBtn: string;
  updatePillLabel: (version: string) => string;
  updateToastText: (version: string) => string;
  updateToastAction: string;
  updateModalTitle: string;
  updateModalBody: (currentVersion: string, nextVersion: string) => string;
  updateModalConfirm: string;
  updateModalCancel: string;
  updateDownloadingLabel: string;
  updateDownloadFailed: string;

  // StartupNotice
  startupNoticeText: string;
  startupNoticeEnable: string;
  startupNoticeClose: string;
}

const JA_STRINGS: UiStrings = {
  loading: "読み込み中...",
  initFailed: "画面の初期化に失敗しました",
  loadTimeout: "データの読み込みがタイムアウトしました。",
  reload: "再読み込み",
  mixerAriaLabel: "アプリ別音量ミキサー",
  noSessionsTitle: "音声セッションが見つかりません",
  noSessionsSub: "ゲームやアプリで音が再生されると、ここにフェーダーが表示されます",

  automationStateAria: "自動調整の状態",
  pinOnTitle: "最前面固定: ON（クリックで解除）",
  pinOffTitle: "最前面に固定",
  pinAria: "最前面固定を切り替え",
  settingsTitle: "設定",
  settingsAria: "設定を開く",

  volumeAria: (appName) => `${appName} の音量`,
  volumeInputTitle: "クリックで音量（0〜100%）を直接入力",
  volumeInputAria: (appName) => `${appName} の音量を数値入力`,
  muteTitle: "ミュート",
  unmuteTitle: "ミュート解除",
  muteAria: (appName) => `${appName} をミュート`,
  unmuteAria: (appName) => `${appName} のミュートを解除`,

  backgroundBehaviorAria: "裏画面時の動作",
  duckToLabel: "DUCK TO",
  decreaseDuckAria: "減衰音量を下げる",
  increaseDuckAria: "減衰音量を上げる",
  delayLabel: "Delay",
  delayTitle: "裏に回ってから適用されるまでの待機時間（秒）",
  delayToggleAria: "Delay のオン／オフを切り替え",
  decreaseDelayAria: "待機時間を減らす",
  increaseDelayAria: "待機時間を増やす",
  delayInputAria: "待機時間（秒）",
  delayPillSuffix: (secs) => ` (${secs}s 後に適用)`,

  defaultOutputAria: "既定の出力デバイスの音量",
  switchOutputAria: "既定の出力デバイスを切り替え",
  switchOutputTitle: (deviceName) => `${deviceName}（クリックで再生デバイスを切替）`,
  outputDevicesAria: "出力デバイス一覧",
  masterVolumeAria: "マスター出力音量",
  masterMuteTitle: "マスターミュート",
  masterUnmuteTitle: "マスターミュート解除",

  settingsHeading: "設定",
  closeLabel: "閉じる",
  closeSettingsAria: "設定を閉じる",
  languageLabel: "言語",
  languageDesc: "表示言語を切り替える",
  themeLabel: "テーマ",
  themeDesc: "パネルの色",
  alwaysOnTopLabel: "最前面に固定",
  alwaysOnTopDesc: "パネルを常に最前面に表示する（ピン留め）",
  hotkeyOpenLabel: "パネルを開く",
  hotkeyOpenDesc: "Focus Fader を開く",
  hotkeyPauseLabel: "一時停止 / 再開",
  hotkeyPauseDesc: "自動調整の一時停止と再開",
  hotkeyNotSet: "未設定",
  hotkeyPressKeys: "キーを入力...",
  hotkeyClearOpenAria: "パネルを開くホットキーを解除",
  hotkeyClearPauseAria: "一時停止 / 再開ホットキーを解除",
  volumeFadeLabel: "音量フェード",
  volumeFadeDesc: "音量が変わる時、短く滑らかに音がフェードする",
  launchAtStartupLabel: "Windows 起動時に起動",
  launchAtStartupDesc: "Windows へのログイン時に常駐を開始する",
  checkUpdatesOnStartupLabel: "起動時にアップデートを確認する",
  checkUpdatesOnStartupDesc: "アプリ起動時に新しいバージョンを1回だけ確認する",
  manualUpdateLabel: "アップデート確認",
  manualUpdateDesc: "公開リリースから最新バージョンを手動で確認する",
  checkNowBtn: "今すぐ確認",
  checkingBtn: "確認中...",
  updateUpToDate: "最新バージョンです",
  updateCheckFailed: "更新を確認できませんでした",
  updateAvailableBadge: (version) => `v${version} が利用可能です`,
  updateNowBtn: "更新する",
  updatePillLabel: (version) => `アップデートがあります (v${version})`,
  updateToastText: (version) => `新しいバージョン v${version} が利用可能です`,
  updateToastAction: "更新を確認",
  updateModalTitle: "アップデートの確認",
  updateModalBody: (currentVersion, nextVersion) =>
    `v${currentVersion} から v${nextVersion} へアップデートします。ダウンロード完了後、アプリを再起動して適用します。`,
  updateModalConfirm: "ダウンロードして再起動",
  updateModalCancel: "キャンセル",
  updateDownloadingLabel: "アップデートをダウンロード中...",
  updateDownloadFailed: "アップデートに失敗しました",

  startupNoticeText: "Windows ログイン時の自動起動は現在オフです（設定からいつでも変更できます）",
  startupNoticeEnable: "自動起動をオン",
  startupNoticeClose: "閉じる",
};

const EN_STRINGS: UiStrings = {
  loading: "Loading...",
  initFailed: "Failed to initialize",
  loadTimeout: "Timed out while loading audio data.",
  reload: "Reload",
  mixerAriaLabel: "Application volume mixer",
  noSessionsTitle: "No audio sessions found",
  noSessionsSub: "Faders appear here when a game or app plays audio",

  automationStateAria: "Automation state",
  pinOnTitle: "Always on top: ON (click to unpin)",
  pinOffTitle: "Pin always on top",
  pinAria: "Toggle always on top",
  settingsTitle: "Settings",
  settingsAria: "Open settings",

  volumeAria: (appName) => `${appName} volume`,
  volumeInputTitle: "Click to type volume (0–100%)",
  volumeInputAria: (appName) => `Type ${appName} volume percentage`,
  muteTitle: "Mute",
  unmuteTitle: "Unmute",
  muteAria: (appName) => `Mute ${appName}`,
  unmuteAria: (appName) => `Unmute ${appName}`,

  backgroundBehaviorAria: "Background behavior",
  duckToLabel: "DUCK TO",
  decreaseDuckAria: "Decrease duck percent",
  increaseDuckAria: "Increase duck percent",
  delayLabel: "Delay",
  delayTitle: "Wait time before applying in background (seconds)",
  delayToggleAria: "Toggle Delay on or off",
  decreaseDelayAria: "Decrease delay seconds",
  increaseDelayAria: "Increase delay seconds",
  delayInputAria: "Delay seconds",
  delayPillSuffix: (secs) => ` (after ${secs}s)`,

  defaultOutputAria: "Default output device volume",
  switchOutputAria: "Switch default output device",
  switchOutputTitle: (deviceName) => `${deviceName} (click to switch output device)`,
  outputDevicesAria: "Output devices",
  masterVolumeAria: "Master output volume",
  masterMuteTitle: "Mute master",
  masterUnmuteTitle: "Unmute master",

  settingsHeading: "SETTINGS",
  closeLabel: "Close",
  closeSettingsAria: "Close settings",
  languageLabel: "Language",
  languageDesc: "Switch display language",
  themeLabel: "Theme",
  themeDesc: "Panel color",
  alwaysOnTopLabel: "Always on top",
  alwaysOnTopDesc: "Keep panel above other windows (pin)",
  hotkeyOpenLabel: "Open",
  hotkeyOpenDesc: "Open Focus Fader",
  hotkeyPauseLabel: "Pause / Resume",
  hotkeyPauseDesc: "Pause or resume auto-fading",
  hotkeyNotSet: "Not set",
  hotkeyPressKeys: "Press keys...",
  hotkeyClearOpenAria: "Clear Open hotkey",
  hotkeyClearPauseAria: "Clear Pause / Resume hotkey",
  volumeFadeLabel: "Volume fade",
  volumeFadeDesc: "Smoothly fade volume on transitions",
  launchAtStartupLabel: "Launch at startup",
  launchAtStartupDesc: "Start in system tray when Windows signs in",
  checkUpdatesOnStartupLabel: "Check for updates on startup",
  checkUpdatesOnStartupDesc: "Check once for a new version when the app launches",
  manualUpdateLabel: "Check for updates",
  manualUpdateDesc: "Manually check GitHub Releases for a newer version",
  checkNowBtn: "Check now",
  checkingBtn: "Checking...",
  updateUpToDate: "You are up to date",
  updateCheckFailed: "Could not check for updates",
  updateAvailableBadge: (version) => `v${version} available`,
  updateNowBtn: "Update",
  updatePillLabel: (version) => `Update available (v${version})`,
  updateToastText: (version) => `New version v${version} is available`,
  updateToastAction: "Review update",
  updateModalTitle: "Confirm Update",
  updateModalBody: (currentVersion, nextVersion) =>
    `Update from v${currentVersion} to v${nextVersion}. The app will restart automatically once the download completes.`,
  updateModalConfirm: "Download & Restart",
  updateModalCancel: "Cancel",
  updateDownloadingLabel: "Downloading update...",
  updateDownloadFailed: "Update failed",

  startupNoticeText: "Launch at Windows sign-in is currently off (changeable anytime in Settings)",
  startupNoticeEnable: "Enable startup",
  startupNoticeClose: "Close",
};

export function normalizeLanguage(lang?: string | null): Language {
  return lang === "en" ? "en" : "ja";
}

export function getStrings(lang?: Language | string | null): UiStrings {
  return normalizeLanguage(lang) === "en" ? EN_STRINGS : JA_STRINGS;
}
