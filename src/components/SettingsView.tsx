import React, { useEffect, useState } from "react";
import type {
  Language,
  SettingsDto,
  SettingsPatchDto,
  ThemeId,
  UpdateStatusDto,
} from "../types/audio";
import { normalizeThemeId, THEME_SWATCHES } from "../lib/themes";
import { formatCapturedHotkey, formatHotkeyDisplay } from "../lib/hotkey";
import { getStrings, normalizeLanguage } from "../lib/i18n";

interface SettingsViewProps {
  settings: SettingsDto;
  updateStatus: UpdateStatusDto;
  onUpdate: (patch: SettingsPatchDto) => Promise<void>;
  onCheckForUpdates: () => void;
  onOpenUpdateModal: () => void;
  onClose?: () => void;
}

type CaptureTarget = "openPanel" | "togglePause" | null;

/**
 * Settings screen (opened via the header gear icon in a dedicated window).
 * All single-line Japanese descriptions match the finalized specification verbatim.
 * Theme selector uses single ground-color dots with no superfluous theme name text.
 */
export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  updateStatus,
  onUpdate,
  onCheckForUpdates,
  onOpenUpdateModal,
  onClose,
}) => {
  const language: Language = normalizeLanguage(settings.language);
  const t = getStrings(language);
  const [capturing, setCapturing] = useState<CaptureTarget>(null);
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);

  useEffect(() => {
    if (!capturing) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        setCapturing(null);
        setHotkeyError(null);
        return;
      }

      const formatted = formatCapturedHotkey(e);
      if (!formatted) {
        return;
      }

      const patch: SettingsPatchDto =
        capturing === "openPanel"
          ? { hotkeyOpenPanel: formatted }
          : { hotkeyTogglePause: formatted };

      setCapturing(null);
      setHotkeyError(null);
      onUpdate(patch).catch((err: unknown) => {
        setHotkeyError(err instanceof Error ? err.message : String(err));
      });
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [capturing, onUpdate]);

  const applyTheme = (theme: ThemeId) => {
    void onUpdate({ theme });
  };

  const applyLanguage = (nextLang: Language) => {
    if (nextLang !== language) {
      void onUpdate({ language: nextLang });
    }
  };

  const clearHotkey = (target: "openPanel" | "togglePause") => {
    setHotkeyError(null);
    const patch: SettingsPatchDto =
      target === "openPanel" ? { hotkeyOpenPanel: "" } : { hotkeyTogglePause: "" };
    void onUpdate(patch);
  };

  return (
    <div className="settings-shell">
      <header className="settings-header">
        <div className="brand-lockup">
          <span className="brand-luna">LUNA FOCUS FADER</span>
          <span className="settings-title">{t.settingsHeading}</span>
        </div>
        {onClose && (
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label={t.closeSettingsAria}
            title={t.closeLabel}
          >
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <path
                d="M4 4L12 12M12 4L4 12"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
              />
            </svg>
          </button>
        )}
      </header>

      <main className="settings-body">
        {/* LANGUAGE & THEME */}
        <section className="settings-card">
          <div className="setting-row">
            <div className="setting-copy">
              <span className="setting-label">{t.languageLabel}</span>
              <span className="setting-desc">{t.languageDesc}</span>
            </div>
            <div className="display-segmented" role="radiogroup" aria-label={t.languageLabel}>
              <button
                type="button"
                role="radio"
                aria-checked={language === "ja"}
                className={`seg-btn ${language === "ja" ? "is-active" : ""}`}
                onClick={() => applyLanguage("ja")}
              >
                日本語
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={language === "en"}
                className={`seg-btn ${language === "en" ? "is-active" : ""}`}
                onClick={() => applyLanguage("en")}
              >
                English
              </button>
            </div>
          </div>

          <div className="divider-line" />

          <div className="setting-copy">
            <span className="setting-label">{t.themeLabel}</span>
            <span className="setting-desc">{t.themeDesc}</span>
          </div>
          <div className="theme-dots" role="radiogroup" aria-label={t.themeLabel}>
            {THEME_SWATCHES.map((swatch) => {
              const selected = normalizeThemeId(settings.theme) === swatch.id;
              return (
                <button
                  key={swatch.id}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  aria-label={swatch.id}
                  className={`theme-dot-btn ${selected ? "is-selected" : ""}`}
                  style={
                    {
                      "--dot-border": swatch.dotBorderColor,
                    } as React.CSSProperties
                  }
                  onClick={() => applyTheme(swatch.id)}
                >
                  <span
                    className="theme-dot-clip"
                    style={{ backgroundColor: swatch.groundColor }}
                    aria-hidden="true"
                  >
                    <span
                      className="theme-dot-fill"
                      style={{
                        background: `linear-gradient(90deg, ${swatch.groundColor} 0 50%, ${swatch.accentColor} 50% 100%)`,
                      }}
                    />
                  </span>
                </button>
              );
            })}
          </div>
        </section>

        {/* HOTKEYS (key-capture for Stream Deck / gaming use) */}
        <section className="settings-card">
          <div className="setting-row">
            <div className="setting-copy">
              <span className="setting-label">{t.hotkeyOpenLabel}</span>
              <span className="setting-desc">{t.hotkeyOpenDesc}</span>
            </div>
            <div className="hotkey-group">
              <button
                type="button"
                className={`hotkey-capture-btn ${
                  capturing === "openPanel" ? "is-capturing" : ""
                } ${!settings.hotkeys.openPanel ? "is-empty" : ""}`}
                onClick={() =>
                  setCapturing((prev) => (prev === "openPanel" ? null : "openPanel"))
                }
              >
                {capturing === "openPanel"
                  ? t.hotkeyPressKeys
                  : formatHotkeyDisplay(settings.hotkeys.openPanel, t.hotkeyNotSet)}
              </button>
              {settings.hotkeys.openPanel && (
                <button
                  type="button"
                  className="hotkey-clear-btn"
                  aria-label={t.hotkeyClearOpenAria}
                  onClick={() => clearHotkey("openPanel")}
                >
                  ×
                </button>
              )}
            </div>
          </div>

          <div className="divider-line" />

          <div className="setting-row">
            <div className="setting-copy">
              <span className="setting-label">{t.hotkeyPauseLabel}</span>
              <span className="setting-desc">{t.hotkeyPauseDesc}</span>
            </div>
            <div className="hotkey-group">
              <button
                type="button"
                className={`hotkey-capture-btn ${
                  capturing === "togglePause" ? "is-capturing" : ""
                } ${!settings.hotkeys.togglePause ? "is-empty" : ""}`}
                onClick={() =>
                  setCapturing((prev) => (prev === "togglePause" ? null : "togglePause"))
                }
              >
                {capturing === "togglePause"
                  ? t.hotkeyPressKeys
                  : formatHotkeyDisplay(settings.hotkeys.togglePause, t.hotkeyNotSet)}
              </button>
              {settings.hotkeys.togglePause && (
                <button
                  type="button"
                  className="hotkey-clear-btn"
                  aria-label={t.hotkeyClearPauseAria}
                  onClick={() => clearHotkey("togglePause")}
                >
                  ×
                </button>
              )}
            </div>
          </div>

          {hotkeyError && <div className="hotkey-error">{hotkeyError}</div>}
        </section>

        {/* STARTUP & UPDATES */}
        <section className="settings-card">
          <div className="setting-row">
            <div className="setting-copy">
              <span className="setting-label">{t.launchAtStartupLabel}</span>
              <span className="setting-desc">{t.launchAtStartupDesc}</span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.launchAtStartup}
              className={`toggle-switch ${settings.launchAtStartup ? "is-on" : ""}`}
              onClick={() =>
                void onUpdate({
                  launchAtStartup: !settings.launchAtStartup,
                  startupPromptDismissed: true,
                })
              }
            >
              <span className="toggle-knob" />
            </button>
          </div>

          <div className="divider-line" />

          <div className="setting-row">
            <div className="setting-copy">
              <span className="setting-label">{t.checkUpdatesOnStartupLabel}</span>
              <span className="setting-desc">{t.checkUpdatesOnStartupDesc}</span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.checkUpdatesOnStartup}
              className={`toggle-switch ${settings.checkUpdatesOnStartup ? "is-on" : ""}`}
              onClick={() =>
                void onUpdate({
                  checkUpdatesOnStartup: !settings.checkUpdatesOnStartup,
                })
              }
            >
              <span className="toggle-knob" />
            </button>
          </div>

          <div className="divider-line" />

          <div className="setting-row">
            <div className="setting-copy">
              <span className="setting-label">{t.manualUpdateLabel}</span>
              <span className="setting-desc">
                {updateStatus.manualCheckFailed
                  ? t.updateCheckFailed
                  : updateStatus.availableVersion
                    ? t.updateAvailableBadge(updateStatus.availableVersion)
                    : updateStatus.manualCheckUpToDate
                      ? t.updateUpToDate
                      : t.manualUpdateDesc}
              </span>
            </div>
            <div className="update-settings-actions">
              {updateStatus.availableVersion && (
                <button
                  type="button"
                  className="update-action-btn is-primary"
                  onClick={onOpenUpdateModal}
                >
                  {t.updateNowBtn}
                </button>
              )}
              <button
                type="button"
                className="update-action-btn"
                disabled={updateStatus.checking || updateStatus.downloading}
                onClick={onCheckForUpdates}
              >
                {updateStatus.checking ? t.checkingBtn : t.checkNowBtn}
              </button>
            </div>
          </div>
        </section>

        <footer className="version-footer">
          <span>LUNA Focus Fader</span>
          <span>v{settings.appVersion}</span>
        </footer>
      </main>
    </div>
  );
};
