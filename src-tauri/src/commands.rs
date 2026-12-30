//! Tauri IPC command handlers exposed to the React mixer panel and settings window.

use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{AppRuntime, MixerSnapshotDto, SettingsDto, SettingsPatchDto};
use crate::updater::{
    check_for_updates as run_update_check, download_and_install_update, UpdateStatusDto,
    UpdaterState, UPDATER_EVENT_NAME,
};
use crate::{
    hide_drawer_if_applicable, open_or_focus_settings_window, refresh_global_hotkeys,
    refresh_tray_language, refresh_tray_status, set_main_panel_focusable, sync_outside_click_watch,
};

#[tauri::command]
pub fn get_snapshot(runtime: State<'_, Arc<AppRuntime>>) -> MixerSnapshotDto {
    runtime.build_ui_snapshot()
}

#[tauri::command]
pub fn set_session_volume(
    runtime: State<'_, Arc<AppRuntime>>,
    session_id: String,
    volume_percent: u8,
) -> Result<(), String> {
    runtime.set_manual_volume(&session_id, volume_percent)
}

#[tauri::command]
pub fn set_session_mute(
    runtime: State<'_, Arc<AppRuntime>>,
    session_id: String,
    muted: bool,
) -> Result<(), String> {
    runtime.set_manual_mute(&session_id, muted)
}

#[tauri::command]
pub fn set_master_volume(
    runtime: State<'_, Arc<AppRuntime>>,
    volume_percent: u8,
) -> Result<(), String> {
    runtime.set_master_volume(volume_percent)
}

#[tauri::command]
pub fn set_master_mute(
    runtime: State<'_, Arc<AppRuntime>>,
    muted: bool,
) -> Result<(), String> {
    runtime.set_master_mute(muted)
}

#[tauri::command]
pub fn set_default_output_device(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    device_id: String,
) -> Result<MixerSnapshotDto, String> {
    let snap = runtime.set_default_output_device(&device_id)?;
    let _ = app.emit("mixer:snapshot", &snap);
    Ok(snap)
}

#[tauri::command]
pub fn set_app_link(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    exe_name: String,
    linked: bool,
) -> Result<SettingsDto, String> {
    let settings = runtime.set_app_link(&exe_name, linked)?;
    let _ = app.emit("settings:updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn set_app_mode(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    exe_name: String,
    mode: String,
) -> Result<SettingsDto, String> {
    let settings = runtime.set_app_mode(&exe_name, &mode)?;
    let _ = app.emit("settings:updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn set_app_duck_percent(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    exe_name: String,
    duck_percent: u8,
) -> Result<SettingsDto, String> {
    let settings = runtime.set_app_duck_percent(&exe_name, duck_percent)?;
    let _ = app.emit("settings:updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn set_app_delay_enabled(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    exe_name: String,
    delay_enabled: bool,
) -> Result<SettingsDto, String> {
    let settings = runtime.set_app_delay_enabled(&exe_name, delay_enabled)?;
    let _ = app.emit("settings:updated", &settings);
    let snap = runtime.build_ui_snapshot();
    let _ = app.emit("mixer:snapshot", &snap);
    Ok(settings)
}

#[tauri::command]
pub fn set_app_delay_seconds(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    exe_name: String,
    delay_seconds: u32,
) -> Result<SettingsDto, String> {
    let settings = runtime.set_app_delay_seconds(&exe_name, delay_seconds)?;
    let _ = app.emit("settings:updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn set_pause_state(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    paused: bool,
    duration_minutes: Option<u32>,
) -> Result<SettingsDto, String> {
    let settings = runtime.set_pause(paused, duration_minutes)?;
    refresh_tray_status(&app, settings.paused);
    let _ = app.emit("settings:updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    patch: SettingsPatchDto,
) -> Result<SettingsDto, String> {
    let (settings, display_changed, hotkeys_changed, language_changed) =
        runtime.apply_settings_patch(patch)?;
    if display_changed {
        // Do not re-call set_decorations/set_skip_taskbar on a visible window when toggling Pin;
        // just update the outside-click watch flag immediately with a short grace window.
        sync_outside_click_watch(&app, runtime.inner(), 150);
    }
    if hotkeys_changed {
        refresh_global_hotkeys(&app, &settings.hotkeys.open_panel, &settings.hotkeys.toggle_pause)?;
    }
    if language_changed {
        refresh_tray_language(&app, &settings.language, settings.paused);
    }
    let _ = app.emit("settings:updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub async fn open_settings(app: AppHandle) -> Result<(), String> {
    open_or_focus_settings_window(&app)
}

#[tauri::command]
pub fn hide_panel(app: AppHandle, runtime: State<'_, Arc<AppRuntime>>) {
    hide_drawer_if_applicable(&app, &runtime);
}

#[tauri::command]
pub fn close_settings(app: AppHandle) {
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.close();
    }
}

#[tauri::command]
pub fn set_panel_focusable(app: AppHandle, focusable: bool) {
    set_main_panel_focusable(&app, focusable);
}

#[tauri::command]
pub fn get_update_status(updater: State<'_, Arc<UpdaterState>>) -> UpdateStatusDto {
    updater.snapshot()
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    updater: State<'_, Arc<UpdaterState>>,
) -> Result<UpdateStatusDto, String> {
    Ok(run_update_check(app, Arc::clone(updater.inner()), true).await)
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    runtime: State<'_, Arc<AppRuntime>>,
    updater: State<'_, Arc<UpdaterState>>,
) -> Result<(), String> {
    download_and_install_update(
        app,
        Arc::clone(runtime.inner()),
        Arc::clone(updater.inner()),
    )
    .await
}

#[tauri::command]
pub fn dismiss_update_toast(
    app: AppHandle,
    updater: State<'_, Arc<UpdaterState>>,
    version: String,
) -> UpdateStatusDto {
    let dto = updater.dismiss_toast(&version);
    let _ = app.emit(UPDATER_EVENT_NAME, &dto);
    dto
}
