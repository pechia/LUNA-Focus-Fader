//! Tauri official updater integration (`tauri-plugin-updater` + `tauri-plugin-process`).
//!
//! Design guarantees:
//! - Startup check runs at most once per launch when `check_updates_on_startup` is enabled.
//! - Missing `latest.json`, HTTP 404, offline state, or fetch failure during the startup check
//!   stays silent. A check requested by the user reports that it could not be completed.
//! - Downloads and installation only happen after explicit user confirmation.
//! - Before restarting to apply an update, all managed audio sessions are restored cleanly.
//! - Debug builds only: `LUNA_UPDATER_ENDPOINT_OVERRIDE` overrides the check endpoint for
//!   local end-to-end verification (signature verification still applies). Release builds do
//!   not contain this switch.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

use crate::state::AppRuntime;

pub const UPDATER_EVENT_NAME: &str = "updater:status";
#[cfg(debug_assertions)]
const ENDPOINT_OVERRIDE_ENV: &str = "LUNA_UPDATER_ENDPOINT_OVERRIDE";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatusDto {
    pub checking: bool,
    pub available_version: Option<String>,
    pub release_notes: Option<String>,
    pub downloading: bool,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub error: Option<String>,
    pub toast_dismissed_version: Option<String>,
    pub manual_check_up_to_date: bool,
    /// The last user-requested check could not reach or read the release information.
    pub manual_check_failed: bool,
}

#[derive(Default)]
pub struct UpdaterState {
    inner: Mutex<UpdateStatusDto>,
}

impl UpdaterState {
    pub fn snapshot(&self) -> UpdateStatusDto {
        self.inner
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn dismiss_toast(&self, version: &str) -> UpdateStatusDto {
        let dto = if let Ok(mut g) = self.inner.lock() {
            g.toast_dismissed_version = Some(version.to_string());
            g.clone()
        } else {
            UpdateStatusDto::default()
        };
        dto
    }

    fn update_and_emit<F>(&self, app: &AppHandle, mutate: F) -> UpdateStatusDto
    where
        F: FnOnce(&mut UpdateStatusDto),
    {
        let dto = if let Ok(mut g) = self.inner.lock() {
            mutate(&mut g);
            g.clone()
        } else {
            UpdateStatusDto::default()
        };
        let _ = app.emit(UPDATER_EVENT_NAME, &dto);
        dto
    }
}

fn build_updater(
    app: &AppHandle,
    runtime: Option<Arc<AppRuntime>>,
) -> Result<tauri_plugin_updater::Updater, String> {
    let mut builder = app.updater_builder().timeout(Duration::from_secs(15));
    if let Some(rt) = runtime {
        builder = builder.on_before_exit(move || {
            rt.shutdown_restore_all();
        });
    }
    #[cfg(debug_assertions)]
    if let Ok(raw) = std::env::var(ENDPOINT_OVERRIDE_ENV) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = url::Url::parse(trimmed)
                .map_err(|e| format!("invalid updater endpoint override: {e}"))?;
            builder = builder
                .endpoints(vec![parsed])
                .map_err(|e| format!("failed to configure updater endpoint override: {e}"))?;
        }
    }
    builder
        .build()
        .map_err(|e| format!("failed to build updater: {e}"))
}

/// Checks for an available update once.
///
/// A failed check is silent at startup; a manual one sets `manual_check_failed`.
pub async fn check_for_updates(
    app: AppHandle,
    state: Arc<UpdaterState>,
    manual: bool,
) -> UpdateStatusDto {
    // Avoid overlapping checks or interrupting an active download.
    {
        let current = state.snapshot();
        if current.checking || current.downloading {
            return current;
        }
    }

    state.update_and_emit(&app, |s| {
        s.checking = true;
        s.error = None;
        if manual {
            s.manual_check_up_to_date = false;
            s.manual_check_failed = false;
        }
    });

    let check_result = match build_updater(&app, None) {
        Ok(updater) => updater.check().await.map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };

    match check_result {
        Ok(Some(update)) => {
            let version = update.version.clone();
            let notes = update.body.clone();
            state.update_and_emit(&app, |s| {
                s.checking = false;
                s.available_version = Some(version);
                s.release_notes = notes;
                s.error = None;
                s.manual_check_up_to_date = false;
                s.manual_check_failed = false;
            })
        }
        Err(_) => {
            // Keep a version found earlier: failing to ask again does not make it go away.
            state.update_and_emit(&app, |s| {
                s.checking = false;
                s.manual_check_up_to_date = false;
                s.manual_check_failed = manual;
            })
        }
        Ok(None) => {
            state.update_and_emit(&app, |s| {
                s.checking = false;
                s.available_version = None;
                s.release_notes = None;
                s.error = None;
                s.manual_check_up_to_date = manual;
                s.manual_check_failed = false;
            })
        }
    }
}

/// Downloads the verified update package with progress updates, restores all managed
/// audio sessions cleanly, and restarts the application to apply the update.
pub async fn download_and_install_update(
    app: AppHandle,
    runtime: Arc<AppRuntime>,
    state: Arc<UpdaterState>,
) -> Result<(), String> {
    {
        let current = state.snapshot();
        if current.downloading {
            return Ok(());
        }
    }

    state.update_and_emit(&app, |s| {
        s.downloading = true;
        s.downloaded_bytes = 0;
        s.total_bytes = None;
        s.error = None;
    });

    let updater = match build_updater(&app, Some(Arc::clone(&runtime))) {
        Ok(u) => u,
        Err(err) => {
            state.update_and_emit(&app, |s| {
                s.downloading = false;
                s.error = Some(err.clone());
            });
            return Err(err);
        }
    };

    let update = match updater.check().await {
        Ok(Some(u)) => u,
        Ok(None) => {
            state.update_and_emit(&app, |s| {
                s.downloading = false;
                s.available_version = None;
                s.error = None;
            });
            return Ok(());
        }
        Err(e) => {
            let msg = format!("アップデート情報の取得に失敗しました: {e}");
            state.update_and_emit(&app, |s| {
                s.downloading = false;
                s.error = Some(msg.clone());
            });
            return Err(msg);
        }
    };

    let app_progress = app.clone();
    let state_progress = Arc::clone(&state);
    let install_res = update
        .download_and_install(
            move |chunk_len, content_len| {
                state_progress.update_and_emit(&app_progress, |s| {
                    s.downloaded_bytes = s.downloaded_bytes.saturating_add(chunk_len as u64);
                    if content_len.is_some() {
                        s.total_bytes = content_len;
                    }
                });
            },
            || {},
        )
        .await;

    match install_res {
        Ok(()) => {
            // Cleanly restore all ducked/muted audio sessions before restarting.
            runtime.shutdown_restore_all();
            app.restart();
        }
        Err(e) => {
            // The installer could not be started after the exit restore had already run.
            runtime.cancel_shutdown();
            let msg = format!("ダウンロードまたは適用に失敗しました: {e}");
            state.update_and_emit(&app, |s| {
                s.downloading = false;
                s.error = Some(msg.clone());
            });
            Err(msg)
        }
    }
}
