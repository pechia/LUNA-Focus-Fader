import React, { useCallback, useEffect, useMemo, useState } from "react";
import type {
  BackgroundMode,
  MixerSnapshotDto,
  SettingsPatchDto,
  UpdateStatusDto,
} from "./types/audio";
import { getBridge } from "./lib/bridge";
import { getStrings, normalizeLanguage } from "./lib/i18n";
import { applyThemeToDocument } from "./lib/themes";
import { Header } from "./components/Header";
import { ChannelStrip } from "./components/ChannelStrip";
import { MasterOutputBar } from "./components/MasterOutputBar";
import { SettingsView } from "./components/SettingsView";
import { UpdateModal } from "./components/UpdateModal";
import { isTauriEnvironment } from "./lib/bridge";

const EMPTY_UPDATE_STATUS: UpdateStatusDto = {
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

function isSettingsUrlParam(): boolean {
  if (typeof window === "undefined") return false;
  const params = new URLSearchParams(window.location.search);
  return params.get("view") === "settings" || window.location.hash === "#settings";
}

export const App: React.FC = () => {
  const bridge = useMemo(() => getBridge(), []);
  const [isSettingsRoute, setIsSettingsRoute] = useState<boolean>(() => isSettingsUrlParam());
  const [snapshot, setSnapshot] = useState<MixerSnapshotDto | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [inlineSettingsOpen, setInlineSettingsOpen] = useState(false);
  const [updateStatus, setUpdateStatus] = useState<UpdateStatusDto>(EMPTY_UPDATE_STATUS);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);

  // Detect dedicated Tauri settings window by window label (avoids query-string WebviewUrl issues on Windows)
  useEffect(() => {
    if (!isTauriEnvironment()) return;
    let active = true;
    import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) => {
        if (!active) return;
        if (getCurrentWindow().label === "settings") {
          setIsSettingsRoute(true);
        }
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  // Initial load + real-time subscriptions (with defensive timeout fallback)
  const loadInitialSnapshot = useCallback(() => {
    setLoadError(null);
    let settled = false;
    const timer = window.setTimeout(() => {
      if (!settled) {
        const fallbackLang =
          typeof navigator !== "undefined" && navigator.language?.toLowerCase().startsWith("en")
            ? "en"
            : "ja";
        setLoadError(getStrings(fallbackLang).loadTimeout);
      }
    }, 5000);

    bridge
      .getSnapshot()
      .then((initial) => {
        settled = true;
        window.clearTimeout(timer);
        setSnapshot(initial);
        setLoadError(null);
        applyThemeToDocument(initial.settings.theme);
      })
      .catch((err: unknown) => {
        settled = true;
        window.clearTimeout(timer);
        setLoadError(err instanceof Error ? err.message : String(err));
      });
  }, [bridge]);

  useEffect(() => {
    let active = true;
    let unsubSnap: (() => void) | null = null;
    let unsubSettings: (() => void) | null = null;
    let unsubUpdate: (() => void) | null = null;

    loadInitialSnapshot();

    bridge
      .getUpdateStatus()
      .then((status) => {
        if (active) setUpdateStatus(status);
      })
      .catch(() => {});

    bridge
      .subscribeSnapshot((next) => {
        if (!active) return;
        setSnapshot(next);
        setLoadError(null);
        applyThemeToDocument(next.settings.theme);
      })
      .then((unsub) => {
        unsubSnap = unsub;
      })
      .catch(() => {});

    bridge
      .subscribeSettings((nextSettings) => {
        if (!active) return;
        applyThemeToDocument(nextSettings.theme);
        setSnapshot((prev) => (prev ? { ...prev, settings: nextSettings } : prev));
      })
      .then((unsub) => {
        unsubSettings = unsub;
      })
      .catch(() => {});

    bridge
      .subscribeUpdateStatus((status) => {
        if (!active) return;
        setUpdateStatus(status);
      })
      .then((unsub) => {
        unsubUpdate = unsub;
      })
      .catch(() => {});

    return () => {
      active = false;
      if (unsubSnap) unsubSnap();
      if (unsubSettings) unsubSettings();
      if (unsubUpdate) unsubUpdate();
    };
  }, [bridge, loadInitialSnapshot]);

  // Esc hides the drawer in main panel mode
  useEffect(() => {
    if (isSettingsRoute) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (inlineSettingsOpen) {
          setInlineSettingsOpen(false);
        } else {
          void bridge.hidePanel();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [bridge, inlineSettingsOpen, isSettingsRoute]);

  // Keep the main panel non-activating during slider/button interactions,
  // and only temporarily allow keyboard focus while a text input is active.
  useEffect(() => {
    if (isSettingsRoute || !bridge.isTauri) return;

    const isTextEditable = (target: EventTarget | null): boolean => {
      if (!(target instanceof HTMLElement)) return false;
      if (target.closest(".volume-readout")) return true;
      if (target.isContentEditable) return true;
      if (target instanceof HTMLTextAreaElement) return !target.disabled && !target.readOnly;
      if (target instanceof HTMLInputElement) {
        if (target.disabled || target.readOnly) return false;
        const t = (target.type || "text").toLowerCase();
        return !["range", "checkbox", "radio", "button", "submit", "reset", "color", "file", "hidden"].includes(t);
      }
      return false;
    };

    let focusableActive = false;
    const enableFocusable = () => {
      if (!focusableActive) {
        focusableActive = true;
        void bridge.setPanelFocusable(true);
      }
    };
    const disableFocusable = () => {
      if (focusableActive) {
        focusableActive = false;
        void bridge.setPanelFocusable(false);
      }
    };

    const onPointerDown = (e: PointerEvent) => {
      if (isTextEditable(e.target)) {
        enableFocusable();
      } else {
        disableFocusable();
      }
    };
    const onFocusIn = (e: FocusEvent) => {
      if (isTextEditable(e.target)) {
        enableFocusable();
      }
    };
    const onFocusOut = (e: FocusEvent) => {
      if (!isTextEditable(e.relatedTarget)) {
        disableFocusable();
      }
    };

    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("focusin", onFocusIn, true);
    document.addEventListener("focusout", onFocusOut, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("focusin", onFocusIn, true);
      document.removeEventListener("focusout", onFocusOut, true);
      disableFocusable();
    };
  }, [bridge, isSettingsRoute]);

  const handleVolumeChange = useCallback(
    (sessionId: string, volumePercent: number) => {
      // Optimistic in-place update — keeps DOM & VU meter continuous.
      // Raising volume above 0% immediately releases auto-mute/mute visually as well.
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.id === sessionId
                  ? {
                      ...s,
                      volumePercent,
                      muted: volumePercent > 0 ? false : s.muted,
                      automationActive: false,
                    }
                  : s,
              ),
            }
          : prev,
      );
      void bridge.setSessionVolume(sessionId, volumePercent);
    },
    [bridge],
  );

  const handleMuteToggle = useCallback(
    (sessionId: string, muted: boolean) => {
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.id === sessionId ? { ...s, muted, automationActive: false } : s,
              ),
            }
          : prev,
      );
      void bridge.setSessionMute(sessionId, muted);
    },
    [bridge],
  );

  const handleLinkToggle = useCallback(
    (exeName: string, linked: boolean) => {
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.exeName === exeName ? { ...s, linked } : s,
              ),
            }
          : prev,
      );
      void bridge.setAppLink(exeName, linked);
    },
    [bridge],
  );

  const handleModeChange = useCallback(
    (exeName: string, mode: BackgroundMode) => {
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.exeName === exeName ? { ...s, mode } : s,
              ),
            }
          : prev,
      );
      void bridge.setAppMode(exeName, mode);
    },
    [bridge],
  );

  const handleDuckPercentChange = useCallback(
    (exeName: string, duckPercent: number) => {
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.exeName === exeName ? { ...s, duckPercent } : s,
              ),
            }
          : prev,
      );
      void bridge.setAppDuckPercent(exeName, duckPercent);
    },
    [bridge],
  );

  const handleDelayEnabledChange = useCallback(
    (exeName: string, delayEnabled: boolean) => {
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.exeName === exeName ? { ...s, delayEnabled } : s,
              ),
            }
          : prev,
      );
      void bridge.setAppDelayEnabled(exeName, delayEnabled);
    },
    [bridge],
  );

  const handleDelaySecondsChange = useCallback(
    (exeName: string, delaySeconds: number) => {
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              sessions: prev.sessions.map((s) =>
                s.exeName === exeName ? { ...s, delaySeconds } : s,
              ),
            }
          : prev,
      );
      void bridge.setAppDelaySeconds(exeName, delaySeconds);
    },
    [bridge],
  );

  const handleSetPaused = useCallback(
    (nextPaused: boolean) => {
      void bridge.setPauseState(nextPaused, null).then((settings) => {
        setSnapshot((prev) => (prev ? { ...prev, settings } : prev));
      });
    },
    [bridge],
  );

  const handleToggleAlwaysOnTop = useCallback(() => {
    if (!snapshot) return;
    const nextAlwaysOnTop = !snapshot.settings.alwaysOnTop;
    void bridge.updateSettings({ alwaysOnTop: nextAlwaysOnTop }).then((settings) => {
      setSnapshot((prev) => (prev ? { ...prev, settings } : prev));
    });
  }, [bridge, snapshot]);

  const handleMasterVolumeChange = useCallback(
    (volumePercent: number) => {
      setSnapshot((prev) =>
        prev ? { ...prev, master: { ...prev.master, volumePercent } } : prev,
      );
      void bridge.setMasterVolume(volumePercent);
    },
    [bridge],
  );

  const handleMasterMuteToggle = useCallback(
    (muted: boolean) => {
      setSnapshot((prev) =>
        prev ? { ...prev, master: { ...prev.master, muted } } : prev,
      );
      void bridge.setMasterMute(muted);
    },
    [bridge],
  );

  const handleSelectOutputDevice = useCallback(
    (deviceId: string) => {
      void bridge.setDefaultOutputDevice(deviceId).then((next) => {
        setSnapshot(next);
      });
    },
    [bridge],
  );

  const handleUpdateSettings = useCallback(
    async (patch: SettingsPatchDto) => {
      const settings = await bridge.updateSettings(patch);
      applyThemeToDocument(settings.theme);
      setSnapshot((prev) => (prev ? { ...prev, settings } : prev));
    },
    [bridge],
  );

  const handleOpenSettings = useCallback(() => {
    if (bridge.isTauri) {
      void bridge.openSettings();
    } else {
      setInlineSettingsOpen(true);
    }
  }, [bridge]);

  const handleCheckForUpdates = useCallback(() => {
    void bridge.checkForUpdates().then((status) => {
      setUpdateStatus(status);
    });
  }, [bridge]);

  const handleOpenUpdateModal = useCallback(() => {
    setUpdateModalOpen(true);
  }, []);

  const handleDismissUpdatePill = useCallback(() => {
    if (updateStatus.availableVersion) {
      void bridge.dismissUpdateToast(updateStatus.availableVersion);
    }
  }, [bridge, updateStatus.availableVersion]);

  const handleConfirmInstallUpdate = useCallback(() => {
    void bridge.installUpdate().catch(() => {
      // Error details are propagated via updater:status event; app keeps running.
    });
  }, [bridge]);

  const language = normalizeLanguage(snapshot?.settings.language);
  const t = getStrings(language);

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = language;
    }
  }, [language]);

  if (!snapshot) {
    const initLang =
      typeof navigator !== "undefined" && navigator.language?.toLowerCase().startsWith("en")
        ? "en"
        : "ja";
    const tInit = getStrings(initLang);
    return (
      <div className={isSettingsRoute ? "settings-shell" : "luna-shell"}>
        <div className="empty-stage">
          <span>{loadError ? tInit.initFailed : tInit.loading}</span>
          {loadError && <span className="empty-stage-sub">{loadError}</span>}
          {loadError && (
            <button
              type="button"
              className="pause-main-btn"
              onClick={loadInitialSnapshot}
            >
              {tInit.reload}
            </button>
          )}
        </div>
      </div>
    );
  }

  // Dedicated Settings Window (or inline view in browser preview mode)
  if (isSettingsRoute || inlineSettingsOpen) {
    return (
      <>
        <SettingsView
          settings={snapshot.settings}
          updateStatus={updateStatus}
          onUpdate={handleUpdateSettings}
          onCheckForUpdates={handleCheckForUpdates}
          onOpenUpdateModal={handleOpenUpdateModal}
          onClose={
            isSettingsRoute
              ? () => void bridge.closeSettings()
              : () => setInlineSettingsOpen(false)
          }
        />
        {updateModalOpen && (
          <UpdateModal
            language={language}
            currentVersion={snapshot.settings.appVersion}
            status={updateStatus}
            onConfirmInstall={handleConfirmInstallUpdate}
            onClose={() => setUpdateModalOpen(false)}
          />
        )}
      </>
    );
  }

  const visibleUpdatePillVersion =
    updateStatus.availableVersion &&
    updateStatus.toastDismissedVersion !== updateStatus.availableVersion
      ? updateStatus.availableVersion
      : null;

  return (
    <div className="luna-shell">
      <Header
        language={language}
        paused={snapshot.settings.paused}
        pauseUntilEpochMs={snapshot.settings.pauseUntilEpochMs}
        nowEpochMs={snapshot.nowEpochMs}
        alwaysOnTop={snapshot.settings.alwaysOnTop}
        availableUpdateVersion={visibleUpdatePillVersion}
        onSetPaused={handleSetPaused}
        onToggleAlwaysOnTop={handleToggleAlwaysOnTop}
        onOpenSettings={handleOpenSettings}
        onOpenUpdateModal={handleOpenUpdateModal}
        onDismissUpdatePill={handleDismissUpdatePill}
      />

      <main className="mixer-stage" aria-label={t.mixerAriaLabel}>
        {snapshot.sessions.length === 0 ? (
          <div className="empty-stage">
            <span>{t.noSessionsTitle}</span>
            <span className="empty-stage-sub">{t.noSessionsSub}</span>
          </div>
        ) : (
          snapshot.sessions.map((session) => (
            <ChannelStrip
              key={session.id}
              language={language}
              session={session}
              fadeDurationMs={
                snapshot.settings.fadeEnabled ? snapshot.settings.fadeDurationMs : 0
              }
              onVolumeChange={handleVolumeChange}
              onMuteToggle={handleMuteToggle}
              onLinkToggle={handleLinkToggle}
              onModeChange={handleModeChange}
              onDuckPercentChange={handleDuckPercentChange}
              onDelayEnabledChange={handleDelayEnabledChange}
              onDelaySecondsChange={handleDelaySecondsChange}
            />
          ))
        )}
      </main>

      <MasterOutputBar
        language={language}
        master={snapshot.master}
        onMasterVolumeChange={handleMasterVolumeChange}
        onMasterMuteToggle={handleMasterMuteToggle}
        onSelectOutputDevice={handleSelectOutputDevice}
      />

      {updateModalOpen && (
        <UpdateModal
          language={language}
          currentVersion={snapshot.settings.appVersion}
          status={updateStatus}
          onConfirmInstall={handleConfirmInstallUpdate}
          onClose={() => setUpdateModalOpen(false)}
        />
      )}
    </div>
  );
};

export default App;
