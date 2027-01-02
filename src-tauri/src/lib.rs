//! Tauri v2 application setup: system tray residency, cursor-monitor drawer
//! presentation, separate settings window, global hotkeys, WinEvent hook,
//! adaptive reconciliation loop, and clean shutdown audio restoration.

pub mod audio;
pub mod commands;
pub mod platform;
pub mod state;
pub mod updater;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::audio::create_audio_backend;
use crate::platform::focus_hook::{spawn_foreground_hook, ForegroundEventQueue};
use crate::platform::monitor::{compute_drawer_position, cursor_monitor_info};
use crate::platform::window::{
    activate_window_for_input, ensure_topmost_no_activate, hide_window_direct,
    set_window_no_activate, spawn_outside_click_hook, update_outside_click_watch,
};
use crate::state::{AppRuntime, WakeReason};
use crate::updater::{check_for_updates as run_update_check, UpdaterState};

const TRAY_ID: &str = "luna-focus-fader-tray";
const ICON_ACTIVE_BYTES: &[u8] = include_bytes!("../icons/tray-active.png");
const ICON_PAUSED_BYTES: &[u8] = include_bytes!("../icons/tray-paused.png");
const PANEL_DESTROY_GRACE_MS: u64 = 200;
const PANEL_SHOW_FOCUS_GRACE_MS: u64 = 600;
static SETTINGS_WINDOW_OPEN: AtomicBool = AtomicBool::new(false);
static PANEL_HIDE_GEN: AtomicU64 = AtomicU64::new(0);
static PANEL_SHOWN_AT_MS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_ms_u64() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(windows)]
fn webview_hwnd_raw(win: &tauri::WebviewWindow) -> isize {
    win.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

#[cfg(not(windows))]
fn webview_hwnd_raw(_win: &tauri::WebviewWindow) -> isize {
    0
}

pub fn sync_outside_click_watch(app: &AppHandle, runtime: &Arc<AppRuntime>, grace_ms: u64) {
    let settings = runtime.current_settings();
    let main_win = app.get_webview_window("main");
    let visible = main_win
        .as_ref()
        .and_then(|w| w.is_visible().ok())
        .unwrap_or_else(|| runtime.is_panel_visible());
    let should_watch = visible && !settings.always_on_top && !is_settings_window_active(app);
    let hwnd = main_win.map(|w| webview_hwnd_raw(&w)).unwrap_or(0);
    update_outside_click_watch(hwnd, should_watch, grace_ms);
}

pub fn set_main_panel_focusable(app: &AppHandle, focusable: bool) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let hwnd = webview_hwnd_raw(&win);
    if focusable {
        activate_window_for_input(hwnd);
    } else {
        set_window_no_activate(hwnd, true);
    }
}

fn is_settings_window_active(_app: &AppHandle) -> bool {
    SETTINGS_WINDOW_OPEN.load(Ordering::SeqCst)
}

fn resolve_config_path(app: &AppHandle) -> PathBuf {
    if let Ok(mut dir) = app.path().app_config_dir() {
        dir.push("config.json");
        return dir;
    }
    PathBuf::from("luna-focus-fader-config.json")
}

fn ensure_main_window(app: &AppHandle, runtime: &Arc<AppRuntime>) -> Option<tauri::WebviewWindow> {
    if let Some(existing) = app.get_webview_window("main") {
        return Some(existing);
    }
    let mut builder = WebviewWindowBuilder::new(
        app,
        "main",
        WebviewUrl::App("index.html".into()),
    )
    .title("LUNA Focus Fader")
    .inner_size(740.0, 490.0)
    .min_inner_size(460.0, 420.0)
    .resizable(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false);

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon).ok()?;
    }

    let win = builder.build().ok()?;
    let h_events = app.clone();
    let rt_events = Arc::clone(runtime);
    win.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => {
            let since_show = now_epoch_ms_u64().saturating_sub(PANEL_SHOWN_AT_MS.load(Ordering::SeqCst));
            if since_show >= PANEL_SHOW_FOCUS_GRACE_MS && !is_settings_window_active(&h_events) {
                hide_drawer_if_applicable(&h_events, &rt_events);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Some(w) = h_events.get_webview_window("main") {
                let hwnd = webview_hwnd_raw(&w);
                set_window_no_activate(hwnd, true);
                let _ = w.hide();
                hide_window_direct(hwnd);
                update_outside_click_watch(hwnd, false, 0);
            }
            rt_events.set_panel_visible(false);
            schedule_main_panel_destroy(&h_events, &rt_events);
        }
        WindowEvent::Destroyed => {
            rt_events.set_panel_visible(false);
            update_outside_click_watch(0, false, 0);
        }
        _ => {}
    });
    Some(win)
}

fn schedule_main_panel_destroy(app: &AppHandle, runtime: &Arc<AppRuntime>) {
    let gen = PANEL_HIDE_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let app_clone = app.clone();
    let rt_clone = Arc::clone(runtime);
    std::thread::Builder::new()
        .name("luna-webview-reaper".to_string())
        .spawn(move || {
            // Brief grace so hide_panel IPC finishes cleanly before destroying WebView2.
            std::thread::sleep(Duration::from_millis(PANEL_DESTROY_GRACE_MS));
            if PANEL_HIDE_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            if rt_clone.is_panel_visible()
                || rt_clone.current_settings().always_on_top
                || is_settings_window_active(&app_clone)
            {
                return;
            }
            let app_ui = app_clone.clone();
            let rt_ui = Arc::clone(&rt_clone);
            let _ = app_clone.run_on_main_thread(move || {
                if PANEL_HIDE_GEN.load(Ordering::SeqCst) != gen
                    || rt_ui.is_panel_visible()
                    || rt_ui.current_settings().always_on_top
                    || is_settings_window_active(&app_ui)
                {
                    return;
                }
                if let Some(win) = app_ui.get_webview_window("main") {
                    update_outside_click_watch(0, false, 0);
                    let _ = win.destroy();
                }
            });
        })
        .ok();
}

pub fn show_main_panel(app: &AppHandle, runtime: &Arc<AppRuntime>) {
    // Cancel any pending idle WebView2 destruction and record show timestamp.
    PANEL_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
    PANEL_SHOWN_AT_MS.store(now_epoch_ms_u64(), Ordering::SeqCst);
    let Some(win) = ensure_main_window(app, runtime) else {
        return;
    };
    if let Some(mon) = cursor_monitor_info() {
        let size = win
            .outer_size()
            .map(|s| (s.width as i32, s.height as i32))
            .unwrap_or((740, 490));
        let (x, y) = compute_drawer_position(mon, size.0, size.1);
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
    let hwnd = webview_hwnd_raw(&win);
    // Apply WS_EX_NOACTIVATE BEFORE win.show() so Tauri/WebView2 wakes up its
    // ICoreWebView2Controller (put_IsVisible(TRUE)) for live meters & IPC events
    // while Windows never activates the window or steals focus from a game.
    set_window_no_activate(hwnd, true);
    let _ = win.show();
    ensure_topmost_no_activate(hwnd);
    runtime.set_panel_visible(true);
    sync_outside_click_watch(app, runtime, 250);
    let snap = runtime.build_ui_snapshot();
    let _ = app.emit("mixer:snapshot", &snap);
    let _ = app.emit("panel:shown", ());
}

pub fn hide_drawer_if_applicable(app: &AppHandle, runtime: &Arc<AppRuntime>) {
    let settings = runtime.current_settings();
    if settings.always_on_top {
        sync_outside_click_watch(app, runtime, 0);
        return;
    }
    let mut hwnd = 0isize;
    if let Some(win) = app.get_webview_window("main") {
        hwnd = webview_hwnd_raw(&win);
        set_window_no_activate(hwnd, true);
        let _ = win.hide();
        hide_window_direct(hwnd);
    }
    runtime.set_panel_visible(false);
    update_outside_click_watch(hwnd, false, 0);
    schedule_main_panel_destroy(app, runtime);
}

pub fn toggle_main_panel(app: &AppHandle, runtime: &Arc<AppRuntime>) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let hwnd = webview_hwnd_raw(&win);
            set_window_no_activate(hwnd, true);
            let _ = win.hide();
            hide_window_direct(hwnd);
            runtime.set_panel_visible(false);
            update_outside_click_watch(hwnd, false, 0);
            schedule_main_panel_destroy(app, runtime);
            return;
        }
    }
    show_main_panel(app, runtime);
}

pub fn apply_display_mode_to_window(app: &AppHandle, _display_mode: &str, _always_on_top: bool) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    // Always Drawer presentation (Window mode retired; pin toggle controls stay-open/topmost persistence).
    let _ = win.set_decorations(false);
    let _ = win.set_skip_taskbar(true);
    let _ = win.set_always_on_top(true);
    set_window_no_activate(webview_hwnd_raw(&win), true);
    if let Some(rt) = app.try_state::<Arc<AppRuntime>>() {
        sync_outside_click_watch(app, rt.inner(), 0);
    }
}

pub fn open_or_focus_settings_window(app: &AppHandle) -> Result<(), String> {
    SETTINGS_WINDOW_OPEN.store(true, Ordering::SeqCst);
    if let Some(rt) = app.try_state::<Arc<AppRuntime>>() {
        sync_outside_click_watch(app, rt.inner(), 0);
    }
    if let Some(existing) = app.get_webview_window("settings") {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }

    let lang = app
        .try_state::<Arc<AppRuntime>>()
        .map(|rt| rt.current_settings().language)
        .unwrap_or_else(|| "ja".to_string());
    let title = settings_window_title(&lang);

    let mut builder = WebviewWindowBuilder::new(
        app,
        "settings",
        WebviewUrl::App("index.html".into()),
    )
    .title(title)
    .inner_size(540.0, 620.0)
    .min_inner_size(460.0, 480.0)
    .resizable(true)
    .decorations(true)
    .center();

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon).map_err(|e| {
            SETTINGS_WINDOW_OPEN.store(false, Ordering::SeqCst);
            if let Some(rt) = app.try_state::<Arc<AppRuntime>>() {
                sync_outside_click_watch(app, rt.inner(), 150);
            }
            format!("failed to set settings window icon: {e}")
        })?;
    }

    let res = builder
        .build()
        .map(|win| {
            let h_destroy = app.clone();
            win.on_window_event(move |ev| {
                if matches!(ev, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
                    SETTINGS_WINDOW_OPEN.store(false, Ordering::SeqCst);
                    if let Some(rt) = h_destroy.try_state::<Arc<AppRuntime>>() {
                        sync_outside_click_watch(&h_destroy, rt.inner(), 150);
                    }
                }
            });
            if let Some(rt) = app.try_state::<Arc<AppRuntime>>() {
                sync_outside_click_watch(app, rt.inner(), 0);
            }
        })
        .map_err(|e| {
            SETTINGS_WINDOW_OPEN.store(false, Ordering::SeqCst);
            if let Some(rt) = app.try_state::<Arc<AppRuntime>>() {
                sync_outside_click_watch(app, rt.inner(), 150);
            }
            format!("failed to open settings window: {e}")
        });
    res
}

fn settings_window_title(lang: &str) -> &'static str {
    if lang == "en" {
        "LUNA Focus Fader — Settings"
    } else {
        "LUNA Focus Fader — 設定"
    }
}

fn tray_tooltip_text(lang: &str, paused: bool) -> &'static str {
    if lang == "en" {
        if paused {
            "LUNA Focus Fader — PAUSED"
        } else {
            "LUNA Focus Fader — ACTIVE"
        }
    } else if paused {
        "LUNA Focus Fader — 一時停止中"
    } else {
        "LUNA Focus Fader — 動作中"
    }
}

fn build_tray_menu(app: &AppHandle, lang: &str) -> Result<Menu<tauri::Wry>, tauri::Error> {
    let (open_lbl, pause_lbl, pause_30_lbl, pause_60_lbl, settings_lbl, quit_lbl) = if lang == "en"
    {
        (
            "Open Focus Fader",
            "Pause / Resume",
            "Pause for 30 minutes",
            "Pause for 1 hour",
            "Settings...",
            "Quit LUNA Focus Fader",
        )
    } else {
        (
            "Focus Fader を開く",
            "一時停止 / 再開",
            "30分間一時停止",
            "1時間一時停止",
            "設定...",
            "LUNA Focus Fader を終了",
        )
    };

    let open_item = MenuItem::with_id(app, "open", open_lbl, true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, "toggle_pause", pause_lbl, true, None::<&str>)?;
    let pause_30 = MenuItem::with_id(app, "pause_30", pause_30_lbl, true, None::<&str>)?;
    let pause_60 = MenuItem::with_id(app, "pause_60", pause_60_lbl, true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", settings_lbl, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", quit_lbl, true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &open_item,
            &PredefinedMenuItem::separator(app)?,
            &pause_item,
            &pause_30,
            &pause_60,
            &PredefinedMenuItem::separator(app)?,
            &settings_item,
            &PredefinedMenuItem::separator(app)?,
            &quit_item,
        ],
    )
}

pub fn refresh_tray_status(app: &AppHandle, paused: bool) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let lang = app
        .try_state::<Arc<AppRuntime>>()
        .map(|rt| rt.current_settings().language)
        .unwrap_or_else(|| "ja".to_string());
    let bytes = if paused {
        ICON_PAUSED_BYTES
    } else {
        ICON_ACTIVE_BYTES
    };
    if let Ok(icon) = Image::from_bytes(bytes) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(tray_tooltip_text(&lang, paused)));
}

pub fn refresh_tray_language(app: &AppHandle, lang: &str, paused: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app, lang) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(tray_tooltip_text(lang, paused)));
    }
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.set_title(settings_window_title(lang));
    }
}

pub fn refresh_global_hotkeys(
    app: &AppHandle,
    open_panel: &str,
    toggle_pause: &str,
) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let open_str = open_panel.trim().to_string();
    let pause_str = toggle_pause.trim().to_string();

    // Register both independently: one taken by another app must not disable the other.
    let mut errors: Vec<String> = Vec::new();

    if !open_str.is_empty() {
        let handle = app.clone();
        let res = gs.on_shortcut(open_str.as_str(), move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let h = handle.clone();
                let runtime = handle.state::<Arc<AppRuntime>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    toggle_main_panel(&h, &runtime);
                });
            }
        });
        if let Err(e) = res {
            errors.push(format!("Invalid Open hotkey '{open_str}': {e}"));
        }
    }

    if !pause_str.is_empty() && pause_str != open_str {
        let handle = app.clone();
        let res = gs.on_shortcut(pause_str.as_str(), move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let runtime = handle.state::<Arc<AppRuntime>>().inner().clone();
                if let Ok(settings) = runtime.toggle_pause() {
                    refresh_tray_status(&handle, settings.paused);
                    let _ = handle.emit("settings:updated", &settings);
                }
            }
        });
        if let Err(e) = res {
            errors.push(format!("Invalid Pause/Resume hotkey '{pause_str}': {e}"));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" / "))
    }
}

fn setup_tray(
    app: &AppHandle,
    initial_paused: bool,
    initial_lang: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let menu = build_tray_menu(app, initial_lang)?;

    let icon_bytes = if initial_paused {
        ICON_PAUSED_BYTES
    } else {
        ICON_ACTIVE_BYTES
    };
    let icon = Image::from_bytes(icon_bytes)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip(tray_tooltip_text(initial_lang, initial_paused))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let runtime = app.state::<Arc<AppRuntime>>().inner().clone();
            match event.id.as_ref() {
                "open" => {
                    let h = app.clone();
                    let rt = Arc::clone(&runtime);
                    tauri::async_runtime::spawn(async move {
                        show_main_panel(&h, &rt);
                    });
                }
                "toggle_pause" => {
                    if let Ok(settings) = runtime.toggle_pause() {
                        refresh_tray_status(app, settings.paused);
                        let _ = app.emit("settings:updated", &settings);
                    }
                }
                "pause_30" => {
                    if let Ok(settings) = runtime.set_pause(true, Some(30)) {
                        refresh_tray_status(app, settings.paused);
                        let _ = app.emit("settings:updated", &settings);
                    }
                }
                "pause_60" => {
                    if let Ok(settings) = runtime.set_pause(true, Some(60)) {
                        refresh_tray_status(app, settings.paused);
                        let _ = app.emit("settings:updated", &settings);
                    }
                }
                "settings" => {
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = open_or_focus_settings_window(&handle);
                    });
                }
                "quit" => {
                    runtime.shutdown_restore_all();
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle().clone();
                let runtime = app.state::<Arc<AppRuntime>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    toggle_main_panel(&app, &runtime);
                });
            }
        })
        .build(app)?;

    Ok(())
}

fn spawn_automation_loop(
    app: AppHandle,
    runtime: Arc<AppRuntime>,
    rx: mpsc::Receiver<WakeReason>,
) {
    std::thread::Builder::new()
        .name("luna-automation-loop".to_string())
        .spawn(move || {
            let mut has_deferred = false;
            loop {
                let wait = runtime.adaptive_poll_interval(has_deferred);
                match rx.recv_timeout(wait) {
                    Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                // Drain burst wakes so rapid events coalesce cleanly.
                while rx.try_recv().is_ok() {}

                let app_for_pre = app.clone();
                let (dto, pause_changed, deferred) = runtime.tick_reconcile(move |pre_dto| {
                    let _ = app_for_pre.emit("mixer:snapshot", pre_dto);
                });
                has_deferred = deferred;

                if pause_changed {
                    refresh_tray_status(&app, dto.settings.paused);
                    let _ = app.emit("settings:updated", &dto.settings);
                }
                if runtime.is_panel_visible() {
                    let _ = app.emit("mixer:snapshot", &dto);
                }
            }
        })
        .ok();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Two copies would fight over the same volumes and the same config file.
    if !platform::single_instance::acquire() {
        return;
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            let config_path = resolve_config_path(&handle);

            let (wake_tx, wake_rx) = mpsc::channel::<WakeReason>();
            let fg_queue = Arc::new(ForegroundEventQueue::default());

            let wake_audio = wake_tx.clone();
            let audio = create_audio_backend(move || {
                let _ = wake_audio.send(WakeReason::AudioTopologyOrSession);
            });

            let runtime = Arc::new(AppRuntime::new(config_path, audio, Arc::clone(&fg_queue)));
            runtime.attach_waker(wake_tx.clone());
            app.manage(Arc::clone(&runtime));

            let updater_state = Arc::new(UpdaterState::default());
            app.manage(Arc::clone(&updater_state));

            let initial_settings = runtime.current_settings();
            if initial_settings.check_updates_on_startup {
                let app_for_update = handle.clone();
                let updater_for_boot = Arc::clone(&updater_state);
                std::thread::Builder::new()
                    .name("luna-startup-update-check".to_string())
                    .spawn(move || {
                        // Brief settle delay so startup audio hook & tray initialize cleanly first.
                        std::thread::sleep(Duration::from_secs(2));
                        tauri::async_runtime::spawn(async move {
                            let _ = run_update_check(app_for_update, updater_for_boot, false).await;
                        });
                    })
                    .ok();
            }
            setup_tray(&handle, initial_settings.paused, &initial_settings.language)?;
            apply_display_mode_to_window(
                &handle,
                &initial_settings.display_mode,
                initial_settings.always_on_top,
            );
            let _ = refresh_global_hotkeys(
                &handle,
                &initial_settings.hotkeys.open_panel,
                &initial_settings.hotkeys.toggle_pause,
            );

            // Spawn WinEvent foreground hook.
            let wake_fg = wake_tx.clone();
            spawn_foreground_hook(fg_queue, move || {
                let _ = wake_fg.send(WakeReason::FocusChanged);
            });

            // Spawn adaptive automation & live meter loop + outside-click hook.
            spawn_automation_loop(handle.clone(), Arc::clone(&runtime), wake_rx);
            {
                let h_click = handle.clone();
                let rt_click = Arc::clone(&runtime);
                spawn_outside_click_hook(move || {
                    if is_settings_window_active(&h_click) {
                        return;
                    }
                    let app_ui = h_click.clone();
                    let rt_ui = Arc::clone(&rt_click);
                    let _ = h_click.run_on_main_thread(move || {
                        if !is_settings_window_active(&app_ui) {
                            hide_drawer_if_applicable(&app_ui, &rt_ui);
                        }
                    });
                });
            }

            // Configure main window auto-hide on focus loss (drawer mode) & hide-to-tray on close.
            if let Some(main_win) = app.get_webview_window("main") {
                let h_events = handle.clone();
                let rt_events = Arc::clone(&runtime);
                main_win.on_window_event(move |event| match event {
                    WindowEvent::Focused(false) => {
                        // Treat Settings window as part of this app: keep main panel open while Settings is open.
                        if !is_settings_window_active(&h_events) {
                            hide_drawer_if_applicable(&h_events, &rt_events);
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        // Hide to system tray instead of exiting so focus linking keeps running.
                        api.prevent_close();
                        if let Some(w) = h_events.get_webview_window("main") {
                            let _ = w.hide();
                        }
                        rt_events.set_panel_visible(false);
                    }
                    _ => {}
                });

                // Always start silently in the system tray; never pop up an unrendered
                // window on launch until the user explicitly opens it.
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::set_session_volume,
            commands::set_session_mute,
            commands::set_master_volume,
            commands::set_master_mute,
            commands::set_default_output_device,
            commands::set_app_link,
            commands::set_app_mode,
            commands::set_app_duck_percent,
            commands::set_app_delay_enabled,
            commands::set_app_delay_seconds,
            commands::set_pause_state,
            commands::update_settings,
            commands::open_settings,
            commands::hide_panel,
            commands::close_settings,
            commands::set_panel_focusable,
            commands::get_update_status,
            commands::check_for_updates,
            commands::install_update,
            commands::dismiss_update_toast,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LUNA Focus Fader");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            // Keep Rust audio automation engine & tray resident when all WebView2 windows are destroyed.
            if code.is_none() {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            if let Some(runtime) = app_handle.try_state::<Arc<AppRuntime>>() {
                runtime.shutdown_restore_all();
            }
        }
        _ => {}
    });
}
