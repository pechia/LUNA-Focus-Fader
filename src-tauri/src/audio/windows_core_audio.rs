//! Windows Core Audio backend (dedicated MTA COM worker thread).
//!
//! Design highlights:
//! - Session enumeration & control: `IMMDeviceEnumerator` -> `IAudioSessionManager2`
//!   -> `IAudioSessionControl2` -> `ISimpleAudioVolume` + `IAudioMeterInformation`.
//! - Default device volume display (% units): `IAudioEndpointVolume`.
//! - Active output chain scoping via `focus_fader_core::device_filter::select_output_chain_endpoints`
//!   (default console + default communications + active virtual mixer siblings such as
//!   SteelSeries Sonar Game/Chat/Media/Aux).
//! - Event-driven notifications: `IMMNotificationClient` (device arrival/removal/default
//!   change, ignoring noisy property-only events) and `IAudioSessionNotification`
//!   (new session arrival without busy polling).
//! - Read-before-write & read-after-write verification on every operation, plus
//!   mid-fade manual user intervention abort.

#![cfg(windows)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use focus_fader_core::device_filter::{
    is_excluded_system_session, select_output_chain_endpoints, EndpointDescriptor,
};
use focus_fader_core::fade::build_fade_steps;
use focus_fader_core::names::normalize_exe_name;
use focus_fader_core::ownership::{AudioState, SessionKey, VOLUME_TOLERANCE};

use windows::core::{implement, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, EDataFlow, ERole, IAudioSessionControl, IAudioSessionControl2,
    IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, ISimpleAudioVolume,
    MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};

use crate::audio::{
    AudioBackend, AudioSnapshot, LiveAudioSession, MasterDeviceInfo, OutputDeviceInfo,
};
use crate::platform::process::resolve_process;

/// Event context GUID tagged onto our own `SetMasterVolume` / `SetMute` calls.
const LUNA_AUDIO_EVENT_CTX: GUID = GUID::from_u128(0x6e4a_9b21_4c7d_48e3_9a12_7c5f_1b3e_8f01);

/// How long a volume handle stays usable after its session left the watched devices.
/// Longer than the slowest polling interval, so the next pass can still restore it.
const RETIRED_HANDLE_TTL: Duration = Duration::from_secs(10);

enum AudioCmd {
    Snapshot(mpsc::Sender<AudioSnapshot>),
    ReadState(SessionKey, mpsc::Sender<Result<AudioState, String>>),
    SetVolume(SessionKey, f32, mpsc::Sender<Result<AudioState, String>>),
    SetMute(SessionKey, bool, mpsc::Sender<Result<AudioState, String>>),
    SetMasterVolume(f32, mpsc::Sender<Result<(), String>>),
    SetMasterMute(bool, mpsc::Sender<Result<(), String>>),
    SetDefaultOutputDevice(String, mpsc::Sender<Result<(), String>>),
    FadeVolume {
        key: SessionKey,
        target_volume: f32,
        target_muted: Option<bool>,
        fade_enabled: bool,
        duration_ms: u32,
        reply: mpsc::Sender<Result<AudioState, String>>,
    },
}

pub struct WindowsCoreAudioBackend {
    tx: mpsc::Sender<AudioCmd>,
}

impl WindowsCoreAudioBackend {
    pub fn spawn<F>(on_change: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let callback: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);

        std::thread::Builder::new()
            .name("luna-core-audio-mta".to_string())
            .spawn(move || {
                run_com_worker(rx, callback);
            })
            .expect("failed to spawn Core Audio worker thread");

        Self { tx }
    }
}

impl AudioBackend for WindowsCoreAudioBackend {
    fn snapshot(&self) -> AudioSnapshot {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(AudioCmd::Snapshot(reply_tx)).is_err() {
            return AudioSnapshot::default();
        }
        reply_rx
            .recv_timeout(Duration::from_millis(1500))
            .unwrap_or_default()
    }

    fn set_session_volume(&self, key: &SessionKey, volume: f32) -> Result<AudioState, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::SetVolume(key.clone(), volume.clamp(0.0, 1.0), reply_tx))
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(1500))
            .map_err(|_| "audio worker timeout".to_string())?
    }

    fn set_session_mute(&self, key: &SessionKey, muted: bool) -> Result<AudioState, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::SetMute(key.clone(), muted, reply_tx))
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(1500))
            .map_err(|_| "audio worker timeout".to_string())?
    }

    fn read_session_state(&self, key: &SessionKey) -> Result<AudioState, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::ReadState(key.clone(), reply_tx))
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(1500))
            .map_err(|_| "audio worker timeout".to_string())?
    }

    fn fade_session_volume(
        &self,
        key: &SessionKey,
        target_volume: f32,
        target_muted: Option<bool>,
        fade_enabled: bool,
        duration_ms: u32,
    ) -> Result<AudioState, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::FadeVolume {
                key: key.clone(),
                target_volume: target_volume.clamp(0.0, 1.0),
                target_muted,
                fade_enabled,
                duration_ms,
                reply: reply_tx,
            })
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(3000))
            .map_err(|_| "audio worker fade timeout".to_string())?
    }

    fn set_master_volume(&self, volume: f32) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::SetMasterVolume(volume.clamp(0.0, 1.0), reply_tx))
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(1500))
            .map_err(|_| "audio worker timeout".to_string())?
    }

    fn set_master_mute(&self, muted: bool) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::SetMasterMute(muted, reply_tx))
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(1500))
            .map_err(|_| "audio worker timeout".to_string())?
    }

    fn set_default_output_device(&self, device_id: &str) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(AudioCmd::SetDefaultOutputDevice(
                device_id.to_string(),
                reply_tx,
            ))
            .map_err(|_| "audio worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(2000))
            .map_err(|_| "audio worker timeout".to_string())?
    }
}

#[implement(IMMNotificationClient)]
struct DeviceNotificationClient {
    dirty: Arc<AtomicBool>,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

impl IMMNotificationClient_Impl for DeviceNotificationClient_Impl {
    fn OnDeviceStateChanged(&self, _device_id: &PCWSTR, _new_state: DEVICE_STATE) -> windows::core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        (self.on_change)();
        Ok(())
    }

    fn OnDeviceAdded(&self, _device_id: &PCWSTR) -> windows::core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        (self.on_change)();
        Ok(())
    }

    fn OnDeviceRemoved(&self, _device_id: &PCWSTR) -> windows::core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        (self.on_change)();
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _role: ERole,
        _default_device_id: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender {
            self.dirty.store(true, Ordering::Release);
            (self.on_change)();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _device_id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        // Deliberately ignore noisy property-only changes (do not trigger re-enumeration).
        Ok(())
    }
}

#[implement(IAudioSessionNotification)]
struct SessionCreatedClient {
    on_change: Arc<dyn Fn() + Send + Sync>,
}

impl IAudioSessionNotification_Impl for SessionCreatedClient_Impl {
    fn OnSessionCreated(&self, _new_session: Option<&IAudioSessionControl>) -> windows::core::Result<()> {
        (self.on_change)();
        Ok(())
    }
}

struct ManagedEndpoint {
    device_id: String,
    friendly_name: String,
    manager: IAudioSessionManager2,
    session_notif: Option<IAudioSessionNotification>,
}

struct WorkerState {
    enumerator: IMMDeviceEnumerator,
    endpoints: Vec<ManagedEndpoint>,
    all_output_devices: Vec<OutputDeviceInfo>,
    default_endpoint_vol: Option<(String, String, IAudioEndpointVolume)>,
    topology_dirty: Arc<AtomicBool>,
    on_change: Arc<dyn Fn() + Send + Sync>,
    /// Cached `ISimpleAudioVolume` handles keyed by `SessionKey` for fast fade & control.
    volume_handles: HashMap<SessionKey, ISimpleAudioVolume>,
    /// Handles of sessions that dropped out of the last snapshot (e.g. the default output was
    /// switched while the app kept playing on the old one), kept briefly for restoring them.
    retired_handles: HashMap<SessionKey, (ISimpleAudioVolume, Instant)>,
}

impl WorkerState {
    unsafe fn refresh_endpoints_if_needed(&mut self) {
        if !self.topology_dirty.swap(false, Ordering::AcqRel) && !self.endpoints.is_empty() {
            return;
        }
        self.rebuild_endpoints();
    }

    fn retire_handles(&mut self) {
        let now = Instant::now();
        for (key, handle) in self.volume_handles.drain() {
            self.retired_handles.insert(key, (handle, now));
        }
        self.retired_handles
            .retain(|_, (_, since)| now.duration_since(*since) < RETIRED_HANDLE_TTL);
    }

    unsafe fn rebuild_endpoints(&mut self) {
        // Unregister prior session notifications cleanly.
        for ep in self.endpoints.drain(..) {
            if let Some(notif) = ep.session_notif {
                let _ = ep.manager.UnregisterSessionNotification(&notif);
            }
        }
        self.default_endpoint_vol = None;
        self.all_output_devices.clear();
        self.retire_handles();

        let default_console_id = self
            .enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()
            .and_then(|d| {
                let id = get_device_id(&d)?;
                let name = get_device_friendly_name(&d);
                if let Ok(ep_vol) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    self.default_endpoint_vol = Some((id.clone(), name, ep_vol));
                }
                Some(id)
            });

        let default_comm_id = self
            .enumerator
            .GetDefaultAudioEndpoint(eRender, eCommunications)
            .ok()
            .and_then(|d| get_device_id(&d));

        let Ok(collection) = self
            .enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
        else {
            return;
        };
        let count = collection.GetCount().unwrap_or(0);

        let mut descriptors = Vec::with_capacity(count as usize);
        let mut device_map: HashMap<String, IMMDevice> = HashMap::new();

        for i in 0..count {
            let Ok(device) = collection.Item(i) else {
                continue;
            };
            let Some(device_id) = get_device_id(&device) else {
                continue;
            };
            let friendly_name = get_device_friendly_name(&device);
            descriptors.push(EndpointDescriptor {
                device_id: device_id.clone(),
                friendly_name,
                is_default_console: default_console_id.as_deref() == Some(device_id.as_str()),
                is_default_communications: default_comm_id.as_deref() == Some(device_id.as_str()),
                is_active: true,
            });
            device_map.insert(device_id, device);
        }

        // Store all active render devices for the UI output device switcher.
        let mut all_devs: Vec<OutputDeviceInfo> = descriptors
            .iter()
            .map(|d| OutputDeviceInfo {
                device_id: d.device_id.clone(),
                friendly_name: d.friendly_name.clone(),
                is_default: d.is_default_console,
            })
            .collect();
        all_devs.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.friendly_name.to_lowercase().cmp(&b.friendly_name.to_lowercase()))
        });
        self.all_output_devices = all_devs;

        // Scope strictly to active output chain (default + default comm + active virtual mixer siblings).
        let selected = select_output_chain_endpoints(&descriptors);
        for desc in selected {
            let Some(device) = device_map.get(&desc.device_id) else {
                continue;
            };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let notif: IAudioSessionNotification = SessionCreatedClient {
                on_change: Arc::clone(&self.on_change),
            }
            .into();
            let registered_notif = if manager.RegisterSessionNotification(&notif).is_ok() {
                Some(notif)
            } else {
                None
            };
            self.endpoints.push(ManagedEndpoint {
                device_id: desc.device_id,
                friendly_name: desc.friendly_name,
                manager,
                session_notif: registered_notif,
            });
        }
    }

    unsafe fn collect_snapshot(&mut self) -> AudioSnapshot {
        self.refresh_endpoints_if_needed();

        let master = if let Some((id, name, ep_vol)) = &self.default_endpoint_vol {
            let vol = ep_vol.GetMasterVolumeLevelScalar().unwrap_or(1.0).clamp(0.0, 1.0);
            let muted = ep_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            MasterDeviceInfo {
                device_id: id.clone(),
                friendly_name: name.clone(),
                volume: vol,
                muted,
            }
        } else {
            MasterDeviceInfo::default()
        };

        let mut sessions = Vec::new();
        let mut fresh_handles: HashMap<SessionKey, ISimpleAudioVolume> = HashMap::new();

        for ep in &self.endpoints {
            let Ok(session_enum) = ep.manager.GetSessionEnumerator() else {
                continue;
            };
            let count = session_enum.GetCount().unwrap_or(0);

            for idx in 0..count {
                let Ok(ctrl) = session_enum.GetSession(idx) else {
                    continue;
                };
                let Ok(state_enum) = ctrl.GetState() else {
                    continue;
                };
                if state_enum == AudioSessionStateExpired {
                    continue;
                }
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let is_sys = ctrl2.IsSystemSoundsSession() == S_OK;
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                let proc_info = resolve_process(pid);
                let exe_name = proc_info
                    .as_ref()
                    .map(|p| p.exe_name.clone())
                    .unwrap_or_default();

                if is_excluded_system_session(is_sys, pid, &exe_name) {
                    continue;
                }

                let instance_id = ctrl2
                    .GetSessionInstanceIdentifier()
                    .ok()
                    .and_then(|pwstr| pwstr_to_string_and_free(pwstr))
                    .unwrap_or_default();

                let Ok(vol_iface) = ctrl.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                let volume = vol_iface.GetMasterVolume().unwrap_or(1.0).clamp(0.0, 1.0);
                let muted = vol_iface.GetMute().map(|b| b.as_bool()).unwrap_or(false);

                let peak = ctrl
                    .cast::<IAudioMeterInformation>()
                    .ok()
                    .and_then(|m| m.GetPeakValue().ok())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);

                let display_name = proc_info
                    .as_ref()
                    .map(|p| p.display_name.clone())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        ctrl.GetDisplayName()
                            .ok()
                            .and_then(|pw| pwstr_to_string_and_free(pw))
                            .filter(|s| !s.trim().is_empty())
                    })
                    .unwrap_or_else(|| format!("PID {pid}"));

                let key = SessionKey::new(ep.device_id.clone(), instance_id, pid);
                fresh_handles.insert(key.clone(), vol_iface);

                sessions.push(LiveAudioSession {
                    key,
                    exe_name: normalize_exe_name(&exe_name),
                    exe_path: proc_info.and_then(|p| p.exe_path),
                    display_name,
                    device_name: ep.friendly_name.clone(),
                    state: AudioState::new(volume, muted),
                    peak,
                    is_playing: state_enum == AudioSessionStateActive || peak > 0.004,
                });
            }
        }

        self.retire_handles();
        for key in fresh_handles.keys() {
            self.retired_handles.remove(key);
        }
        self.volume_handles = fresh_handles;
        AudioSnapshot {
            master,
            output_devices: self.all_output_devices.clone(),
            sessions,
            watched_device_ids: self.endpoints.iter().map(|ep| ep.device_id.clone()).collect(),
            ok: !self.endpoints.is_empty() || self.all_output_devices.is_empty(),
        }
    }

    unsafe fn set_master_volume(&mut self, volume: f32) -> Result<(), String> {
        self.refresh_endpoints_if_needed();
        let (_, _, ep_vol) = self
            .default_endpoint_vol
            .as_ref()
            .ok_or_else(|| "default output device not available".to_string())?;
        ep_vol
            .SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), &LUNA_AUDIO_EVENT_CTX)
            .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
        Ok(())
    }

    unsafe fn set_master_mute(&mut self, muted: bool) -> Result<(), String> {
        self.refresh_endpoints_if_needed();
        let (_, _, ep_vol) = self
            .default_endpoint_vol
            .as_ref()
            .ok_or_else(|| "default output device not available".to_string())?;
        ep_vol
            .SetMute(muted, &LUNA_AUDIO_EVENT_CTX)
            .map_err(|e| format!("SetMute failed: {e}"))?;
        Ok(())
    }

    unsafe fn set_default_output_device(&mut self, device_id: &str) -> Result<(), String> {
        set_windows_default_endpoint(device_id)?;
        self.topology_dirty.store(true, Ordering::Release);
        self.rebuild_endpoints();
        (self.on_change)();
        Ok(())
    }

    unsafe fn find_volume_handle(&mut self, key: &SessionKey) -> Option<ISimpleAudioVolume> {
        if let Some(h) = self.volume_handles.get(key) {
            return Some(h.clone());
        }
        // Re-scan once if cache missed (e.g. newly arrived session or handle rotation).
        let _ = self.collect_snapshot();
        self.volume_handles
            .get(key)
            .or_else(|| self.retired_handles.get(key).map(|(h, _)| h))
            .cloned()
    }

    unsafe fn read_state(&mut self, key: &SessionKey) -> Result<AudioState, String> {
        let handle = self
            .find_volume_handle(key)
            .ok_or_else(|| "audio session not found".to_string())?;
        read_volume_iface(&handle)
    }

    unsafe fn set_volume(&mut self, key: &SessionKey, volume: f32) -> Result<AudioState, String> {
        let handle = self
            .find_volume_handle(key)
            .ok_or_else(|| "audio session not found".to_string())?;
        handle
            .SetMasterVolume(volume.clamp(0.0, 1.0), &LUNA_AUDIO_EVENT_CTX)
            .map_err(|e| format!("SetMasterVolume failed: {e}"))?;
        read_volume_iface(&handle)
    }

    unsafe fn set_mute(&mut self, key: &SessionKey, muted: bool) -> Result<AudioState, String> {
        let handle = self
            .find_volume_handle(key)
            .ok_or_else(|| "audio session not found".to_string())?;
        handle
            .SetMute(muted, &LUNA_AUDIO_EVENT_CTX)
            .map_err(|e| format!("SetMute failed: {e}"))?;
        read_volume_iface(&handle)
    }

    unsafe fn fade_volume(
        &mut self,
        key: &SessionKey,
        target_volume: f32,
        target_muted: Option<bool>,
        fade_enabled: bool,
        duration_ms: u32,
    ) -> Result<AudioState, String> {
        let handle = self
            .find_volume_handle(key)
            .ok_or_else(|| "audio session not found".to_string())?;

        // If restoring from mute (target_muted == Some(false)), unmute first.
        // When the session kept its original volume scalar while muted and a smooth
        // fade-in is requested, start the fade from 0.0 right before unmuting so
        // the 500ms fade-in feel is preserved with zero pop.
        let mut start = read_volume_iface(&handle)?;
        if target_muted == Some(false) {
            if start.muted && fade_enabled && duration_ms > 0 && target_volume > VOLUME_TOLERANCE {
                let _ = handle.SetMasterVolume(0.0, &LUNA_AUDIO_EVENT_CTX);
                start.volume = 0.0;
            }
            let _ = handle.SetMute(false, &LUNA_AUDIO_EVENT_CTX);
            start.muted = false;
        }
        let step_interval_ms = 14u32;
        let steps = build_fade_steps(
            start.volume,
            target_volume,
            fade_enabled,
            duration_ms,
            step_interval_ms,
        );

        let mut last_expected = start.volume;
        for (idx, step_vol) in steps.iter().copied().enumerate() {
            if idx > 0 {
                std::thread::sleep(Duration::from_millis(step_interval_ms as u64));
                // Check for manual user intervention mid-fade before writing the next step.
                if let Ok(live) = read_volume_iface(&handle) {
                    if (live.volume - last_expected).abs() > VOLUME_TOLERANCE
                        || (target_muted != Some(true) && live.muted)
                    {
                        // User intervened manually — stop fading immediately and respect user state.
                        return Ok(live);
                    }
                }
            }
            handle
                .SetMasterVolume(step_vol, &LUNA_AUDIO_EVENT_CTX)
                .map_err(|e| format!("fade SetMasterVolume failed: {e}"))?;
            last_expected = step_vol;
        }

        if let Some(m) = target_muted {
            let _ = handle.SetMute(m, &LUNA_AUDIO_EVENT_CTX);
        }

        read_volume_iface(&handle)
    }
}

unsafe fn read_volume_iface(handle: &ISimpleAudioVolume) -> Result<AudioState, String> {
    let vol = handle
        .GetMasterVolume()
        .map_err(|e| format!("GetMasterVolume failed: {e}"))?;
    let muted = handle
        .GetMute()
        .map_err(|e| format!("GetMute failed: {e}"))?
        .as_bool();
    Ok(AudioState::new(vol, muted))
}

unsafe fn get_device_id(device: &IMMDevice) -> Option<String> {
    let pwstr = device.GetId().ok()?;
    pwstr_to_string_and_free(pwstr)
}

unsafe fn get_device_friendly_name(device: &IMMDevice) -> String {
    let Ok(store): Result<IPropertyStore, _> = device.OpenPropertyStore(STGM_READ) else {
        return "Output Device".to_string();
    };
    let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName) else {
        return "Output Device".to_string();
    };
    let s = prop.to_string();
    if s.trim().is_empty() {
        "Output Device".to_string()
    } else {
        s
    }
}

/// Switches Windows' default audio output endpoint using the standard `IPolicyConfig`
/// COM interface (used by EarTrumpet / SoundSwitch on Windows 7–11).
unsafe fn set_windows_default_endpoint(device_id: &str) -> Result<(), String> {
    use windows::core::IUnknown;

    // CLSID_PolicyConfigClient: {870af99c-171d-4f9e-af0d-e63df40c2bc9}
    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    // IID_IPolicyConfig: {f8679f50-850a-41cf-9c72-430f290290c8}
    const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[repr(C)]
    struct PolicyConfigVtbl {
        // IUnknown (0..2)
        query_interface: *const std::ffi::c_void,
        add_ref: *const std::ffi::c_void,
        release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        // IPolicyConfig (3..12)
        _slots: [*const std::ffi::c_void; 10],
        // Slot 13: SetDefaultEndpoint(PCWSTR wszDeviceId, ERole role)
        set_default_endpoint:
            unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
    }

    let unk: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)
        .map_err(|e| format!("PolicyConfig CoCreateInstance failed: {e}"))?;

    let mut raw_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let qi_hr = unk.query(&IID_IPOLICY_CONFIG, &mut raw_ptr);
    if qi_hr.is_err() || raw_ptr.is_null() {
        return Err(format!("IPolicyConfig QueryInterface failed: {qi_hr:?}"));
    }

    let vtbl = *(raw_ptr as *const *const PolicyConfigVtbl);
    let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    let mut last_err: Option<String> = None;

    for role in [eConsole, eMultimedia, eCommunications] {
        let hr = ((*vtbl).set_default_endpoint)(raw_ptr, PCWSTR(wide.as_ptr()), role);
        if hr.is_err() {
            last_err = Some(format!("SetDefaultEndpoint({role:?}) failed: {hr:?}"));
        }
    }

    ((*vtbl).release)(raw_ptr);
    if let Some(e) = last_err {
        return Err(e);
    }
    Ok(())
}

unsafe fn pwstr_to_string_and_free(pwstr: PWSTR) -> Option<String> {
    if pwstr.is_null() {
        return None;
    }
    let s = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0 as *const _));
    s
}

fn run_com_worker(rx: mpsc::Receiver<AudioCmd>, on_change: Arc<dyn Fn() + Send + Sync>) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }

        let enumerator: IMMDeviceEnumerator =
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(_) => {
                    CoUninitialize();
                    return;
                }
            };

        let topology_dirty = Arc::new(AtomicBool::new(true));
        let notif_client: IMMNotificationClient = DeviceNotificationClient {
            dirty: Arc::clone(&topology_dirty),
            on_change: Arc::clone(&on_change),
        }
        .into();
        let _ = enumerator.RegisterEndpointNotificationCallback(&notif_client);

        let mut state = WorkerState {
            enumerator: enumerator.clone(),
            endpoints: Vec::new(),
            all_output_devices: Vec::new(),
            default_endpoint_vol: None,
            topology_dirty,
            on_change,
            volume_handles: HashMap::new(),
            retired_handles: HashMap::new(),
        };

        state.rebuild_endpoints();

        while let Ok(cmd) = rx.recv() {
            match cmd {
                AudioCmd::Snapshot(reply) => {
                    let _ = reply.send(state.collect_snapshot());
                }
                AudioCmd::ReadState(key, reply) => {
                    let _ = reply.send(state.read_state(&key));
                }
                AudioCmd::SetVolume(key, vol, reply) => {
                    let _ = reply.send(state.set_volume(&key, vol));
                }
                AudioCmd::SetMute(key, muted, reply) => {
                    let _ = reply.send(state.set_mute(&key, muted));
                }
                AudioCmd::SetMasterVolume(vol, reply) => {
                    let _ = reply.send(state.set_master_volume(vol));
                }
                AudioCmd::SetMasterMute(muted, reply) => {
                    let _ = reply.send(state.set_master_mute(muted));
                }
                AudioCmd::SetDefaultOutputDevice(device_id, reply) => {
                    let _ = reply.send(state.set_default_output_device(&device_id));
                }
                AudioCmd::FadeVolume {
                    key,
                    target_volume,
                    target_muted,
                    fade_enabled,
                    duration_ms,
                    reply,
                } => {
                    let _ = reply.send(state.fade_volume(
                        &key,
                        target_volume,
                        target_muted,
                        fade_enabled,
                        duration_ms,
                    ));
                }
            }
        }

        for ep in state.endpoints.drain(..) {
            if let Some(notif) = ep.session_notif {
                let _ = ep.manager.UnregisterSessionNotification(&notif);
            }
        }
        let _ = enumerator.UnregisterEndpointNotificationCallback(&notif_client);
        CoUninitialize();
    }
}
