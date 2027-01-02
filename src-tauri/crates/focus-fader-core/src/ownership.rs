//! Session ownership model and non-interference invariants.
//!
//! Core principle ("Do not interfere with user's manual control"):
//! 1. Only sessions explicitly modified by this tool enter `OwnedSessionMap`.
//! 2. Before touching any session, read its live `(volume, muted)` state.
//!    - Never adopt a session the user already muted manually.
//!    - Never raise volume during ducking if current volume is already <= target.
//! 3. After applying an action, re-read the live state to confirm ownership.
//! 4. On every pass, compare live state against what this tool applied:
//!    - If the user manually changed volume or mute while ducked/muted, drop
//!      ownership immediately so the user's new value becomes the authoritative
//!      baseline and restoration is cancelled.
//! 5. If session identity cannot be verified (e.g. empty `instance_id`), defer
//!    restoration (`RestoreDecision::Blocked`) rather than risking unmuting a
//!    user-muted session.

use std::collections::BTreeMap;

/// Tolerance when comparing Core Audio `f32` master volumes (~1.5% to absorb
/// float rounding and Windows mixer quantization).
pub const VOLUME_TOLERANCE: f32 = 0.015;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionKey {
    pub device_id: String,
    pub instance_id: String,
    pub pid: u32,
}

impl SessionKey {
    pub fn new(device_id: impl Into<String>, instance_id: impl Into<String>, pid: u32) -> Self {
        Self {
            device_id: device_id.into(),
            instance_id: instance_id.into(),
            pid,
        }
    }

    /// True if this session has a reliable COM session instance identifier.
    pub fn has_reliable_identity(&self) -> bool {
        !self.instance_id.trim().is_empty() && self.pid != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioState {
    pub volume: f32,
    pub muted: bool,
}

impl AudioState {
    pub fn new(volume: f32, muted: bool) -> Self {
        Self {
            volume: volume.clamp(0.0, 1.0),
            muted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppliedEffect {
    Duck { target_volume: f32 },
    Mute,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnedSession {
    pub key: SessionKey,
    pub exe_name: String,
    /// Snapshot captured immediately before this tool modified the session.
    pub original: AudioState,
    /// The intended background effect.
    pub effect: AppliedEffect,
    /// Last confirmed value written by this tool.
    pub last_applied: AudioState,
    /// Optional active fade bounds `(min_vol, max_vol)` while a fade is in flight,
    /// preventing false user-override detection mid-fade.
    pub in_flight_volume_bounds: Option<(f32, f32)>,
    /// Confirmed only after post-write verification succeeded.
    pub confirmed: bool,
}

impl OwnedSession {
    /// The state to give back, judged from the live state read just before restoring.
    /// `None` means the user has changed the session since, so it must be left alone.
    pub fn restore_target(&self, live: AudioState) -> Option<AudioState> {
        let near = |a: f32, b: f32| (a - b).abs() <= VOLUME_TOLERANCE;
        match self.effect {
            AppliedEffect::Mute => {
                if !live.muted {
                    return None;
                }
                let volume = if near(live.volume, self.last_applied.volume) {
                    self.original.volume
                } else {
                    live.volume
                };
                Some(AudioState::new(volume, self.original.muted))
            }
            AppliedEffect::Duck { target_volume } => {
                if !near(live.volume, target_volume.clamp(0.0, 1.0)) {
                    return None;
                }
                // Muted by the user while ducked: give the volume back but stay muted.
                Some(AudioState::new(
                    self.original.volume,
                    live.muted || self.original.muted,
                ))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationOutcome {
    /// Live state matches what this tool applied; ownership remains valid.
    Consistent,
    /// User manually altered volume or mute; ownership has been revoked.
    UserOverrode,
    /// Session identity is incomplete; restoration must be deferred safely.
    IdentityUncertain,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RestoreDecision {
    /// Safe to restore to the original `(volume, muted)` pair.
    Restore(AudioState),
    /// User overrode the session manually; do not touch it.
    CancelledByUserOverride,
    /// Identity could not be verified; defer restoration.
    DeferredIdentityUncertain,
    /// Session is not owned by this tool; do nothing.
    NotOwned,
}

/// Collection of sessions currently owned (altered) by LUNA Focus Fader.
#[derive(Debug, Default, Clone)]
pub struct OwnedSessionMap {
    entries: BTreeMap<SessionKey, OwnedSession>,
}

impl OwnedSessionMap {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, key: &SessionKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn get(&self, key: &SessionKey) -> Option<&OwnedSession> {
        self.entries.get(key)
    }

    pub fn values(&self) -> impl Iterator<Item = &OwnedSession> {
        self.entries.values()
    }

    /// Checks whether a session is eligible to be modified by `effect` given its
    /// pre-modification live `current` state.
    pub fn can_adopt(key: &SessionKey, current: AudioState, effect: AppliedEffect) -> bool {
        if !key.has_reliable_identity() {
            return false;
        }
        // Never touch a session that the user has already manually muted.
        if current.muted {
            return false;
        }
        match effect {
            AppliedEffect::Mute => true,
            AppliedEffect::Duck { target_volume } => {
                // Never raise volume when ducking; only duck if currently louder.
                current.volume > target_volume.clamp(0.0, 1.0) + VOLUME_TOLERANCE
            }
        }
    }

    /// Registers a newly modified session after pre-read & post-read confirmation.
    ///
    /// Returns `true` if ownership was confirmed and recorded.
    pub fn record_confirmed(
        &mut self,
        key: SessionKey,
        exe_name: String,
        original: AudioState,
        effect: AppliedEffect,
        post_read: AudioState,
    ) -> bool {
        if !key.has_reliable_identity() {
            return false;
        }
        let verified = match effect {
            AppliedEffect::Mute => post_read.muted,
            AppliedEffect::Duck { target_volume } => {
                !post_read.muted
                    && (post_read.volume - target_volume.clamp(0.0, 1.0)).abs() <= VOLUME_TOLERANCE
            }
        };
        if !verified {
            return false;
        }
        let owned = OwnedSession {
            key: key.clone(),
            exe_name,
            original,
            effect,
            last_applied: post_read,
            in_flight_volume_bounds: None,
            confirmed: true,
        };
        self.entries.insert(key, owned);
        true
    }

    /// Updates an already-owned ducked session when the user changes `duck_percent`
    /// while the app is in the background, preserving the original baseline.
    pub fn update_duck_target(
        &mut self,
        key: &SessionKey,
        new_target_volume: f32,
        post_read: AudioState,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        if post_read.muted {
            self.entries.remove(key);
            return false;
        }
        entry.effect = AppliedEffect::Duck {
            target_volume: new_target_volume.clamp(0.0, 1.0),
        };
        entry.last_applied = post_read;
        entry.in_flight_volume_bounds = None;
        true
    }

    /// Marks an owned session as currently executing a smooth fade between `from` and `to`.
    pub fn set_in_flight_bounds(&mut self, key: &SessionKey, from: f32, to: f32) {
        if let Some(entry) = self.entries.get_mut(key) {
            let lo = from.min(to).clamp(0.0, 1.0);
            let hi = from.max(to).clamp(0.0, 1.0);
            entry.in_flight_volume_bounds = Some((lo, hi));
        }
    }

    /// Inspects a live session against our ownership record.
    /// If the user manually altered volume or mute, ownership is revoked immediately.
    pub fn observe_live(&mut self, key: &SessionKey, live: AudioState) -> ObservationOutcome {
        if !key.has_reliable_identity() {
            return ObservationOutcome::IdentityUncertain;
        }
        let Some(entry) = self.entries.get_mut(key) else {
            return ObservationOutcome::Consistent;
        };
        if !entry.confirmed {
            return ObservationOutcome::IdentityUncertain;
        }

        let overridden = match entry.effect {
            AppliedEffect::Mute => {
                // Only un-muting ends our ownership. A volume change on a session we muted
                // becomes the new baseline; the mute is still ours to undo.
                if live.muted
                    && (live.volume - entry.last_applied.volume).abs() > VOLUME_TOLERANCE
                {
                    entry.original.volume = live.volume;
                    entry.last_applied = live;
                }
                !live.muted
            }
            AppliedEffect::Duck { target_volume } => {
                // User manually muted it while we were only ducking.
                if live.muted {
                    true
                } else if let Some((lo, hi)) = entry.in_flight_volume_bounds {
                    live.volume < lo - VOLUME_TOLERANCE || live.volume > hi + VOLUME_TOLERANCE
                } else {
                    (live.volume - target_volume.clamp(0.0, 1.0)).abs() > VOLUME_TOLERANCE
                }
            }
        };

        if overridden {
            self.entries.remove(key);
            ObservationOutcome::UserOverrode
        } else {
            ObservationOutcome::Consistent
        }
    }

    /// If the user muted a session while it was only ducked, returns the state that gives
    /// the volume back and keeps their mute.
    pub fn user_muted_while_ducked(&self, key: &SessionKey, live: AudioState) -> Option<AudioState> {
        let entry = self.entries.get(key)?;
        if !live.muted || !matches!(entry.effect, AppliedEffect::Duck { .. }) {
            return None;
        }
        entry.restore_target(live)
    }

    /// Evaluates whether an owned session can be safely restored right now.
    /// Does NOT remove the entry until `confirm_restored` is called, unless
    /// user override cancelled ownership.
    pub fn evaluate_restore(&mut self, key: &SessionKey, live: AudioState) -> RestoreDecision {
        if !self.entries.contains_key(key) {
            return RestoreDecision::NotOwned;
        }
        match self.observe_live(key, live) {
            ObservationOutcome::UserOverrode => RestoreDecision::CancelledByUserOverride,
            ObservationOutcome::IdentityUncertain => RestoreDecision::DeferredIdentityUncertain,
            ObservationOutcome::Consistent => {
                let original = self.entries.get(key).unwrap().original;
                RestoreDecision::Restore(original)
            }
        }
    }

    /// Removes ownership once restoration succeeded or the session expired.
    pub fn release(&mut self, key: &SessionKey) -> Option<OwnedSession> {
        self.entries.remove(key)
    }

    /// Releases ownership explicitly when the user drags the fader or clicks mute
    /// in LUNA Focus Fader's own mixer UI.
    pub fn release_on_manual_ui_action(&mut self, key: &SessionKey) -> bool {
        self.entries.remove(key).is_some()
    }

    /// Prunes entries whose sessions no longer exist in the current live snapshot.
    pub fn retain_live_keys<F>(&mut self, mut is_live: F) -> Vec<OwnedSession>
    where
        F: FnMut(&SessionKey) -> bool,
    {
        let dead_keys: Vec<SessionKey> = self
            .entries
            .keys()
            .filter(|k| !is_live(k))
            .cloned()
            .collect();
        let mut removed = Vec::with_capacity(dead_keys.len());
        for k in dead_keys {
            if let Some(entry) = self.entries.remove(&k) {
                removed.push(entry);
            }
        }
        removed
    }

    /// Returns whether any session for `exe_name` is currently owned.
    pub fn has_owned_for_exe(&self, exe_name: &str) -> bool {
        self.entries.values().any(|e| e.exe_name == exe_name)
    }

    /// Drains all owned sessions (for clean shutdown restoration).
    pub fn drain_all(&mut self) -> Vec<OwnedSession> {
        let keys: Vec<SessionKey> = self.entries.keys().cloned().collect();
        keys.into_iter()
            .filter_map(|k| self.entries.remove(&k))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str, pid: u32) -> SessionKey {
        SessionKey::new("dev-default", id, pid)
    }

    #[test]
    fn refuses_to_adopt_manually_muted_session() {
        let k = key("inst-1", 100);
        let manually_muted = AudioState::new(0.8, true);
        assert!(!OwnedSessionMap::can_adopt(
            &k,
            manually_muted,
            AppliedEffect::Mute
        ));
        assert!(!OwnedSessionMap::can_adopt(
            &k,
            manually_muted,
            AppliedEffect::Duck { target_volume: 0.2 }
        ));
    }

    #[test]
    fn refuses_to_raise_volume_when_already_below_duck_target() {
        let k = key("inst-1", 100);
        let quiet = AudioState::new(0.10, false);
        assert!(!OwnedSessionMap::can_adopt(
            &k,
            quiet,
            AppliedEffect::Duck { target_volume: 0.20 }
        ));
    }

    #[test]
    fn detects_user_volume_change_during_duck_and_cancels_restore() {
        let mut map = OwnedSessionMap::new();
        let k = key("inst-ff14", 200);
        let original = AudioState::new(0.80, false);
        let ducked = AudioState::new(0.20, false);

        assert!(map.record_confirmed(
            k.clone(),
            "ffxiv_dx11.exe".to_string(),
            original,
            AppliedEffect::Duck { target_volume: 0.20 },
            ducked
        ));

        // Still at 20% -> consistent, safe to restore to 80%
        assert_eq!(
            map.observe_live(&k, AudioState::new(0.20, false)),
            ObservationOutcome::Consistent
        );

        // User raises volume manually to 55% while ducked -> revoke ownership!
        let decision = map.evaluate_restore(&k, AudioState::new(0.55, false));
        assert_eq!(decision, RestoreDecision::CancelledByUserOverride);
        assert!(!map.contains(&k));
    }

    #[test]
    fn detects_user_manual_mute_during_duck_and_cancels_restore() {
        let mut map = OwnedSessionMap::new();
        let k = key("inst-ff14", 200);
        assert!(map.record_confirmed(
            k.clone(),
            "ffxiv_dx11.exe".to_string(),
            AudioState::new(0.90, false),
            AppliedEffect::Duck { target_volume: 0.20 },
            AudioState::new(0.20, false)
        ));

        let decision = map.evaluate_restore(&k, AudioState::new(0.20, true));
        assert_eq!(decision, RestoreDecision::CancelledByUserOverride);
        assert!(!map.contains(&k));
    }

    #[test]
    fn detects_user_unmute_during_tool_mute_and_cancels_restore() {
        let mut map = OwnedSessionMap::new();
        let k = key("inst-manosaba", 300);
        assert!(map.record_confirmed(
            k.clone(),
            "manosaba.exe".to_string(),
            AudioState::new(0.75, false),
            AppliedEffect::Mute,
            AudioState::new(0.75, true)
        ));

        // User manually unmuted while app was still in background
        let decision = map.evaluate_restore(&k, AudioState::new(0.75, false));
        assert_eq!(decision, RestoreDecision::CancelledByUserOverride);
        assert!(!map.contains(&k));
    }

    #[test]
    fn rejects_empty_instance_id_as_unreliable() {
        let bad_key = key("", 500);
        assert!(!OwnedSessionMap::can_adopt(
            &bad_key,
            AudioState::new(0.8, false),
            AppliedEffect::Mute
        ));
    }

    #[test]
    fn volume_only_change_during_tool_mute_keeps_ownership_with_new_baseline() {
        let mut map = OwnedSessionMap::new();
        let k = key("inst-mute", 300);
        assert!(map.record_confirmed(
            k.clone(),
            "game.exe".to_string(),
            AudioState::new(0.75, false),
            AppliedEffect::Mute,
            AudioState::new(0.75, true)
        ));
        // The mute is still ours, so it must still be undone on focus.
        assert_eq!(
            map.evaluate_restore(&k, AudioState::new(0.40, true)),
            RestoreDecision::Restore(AudioState::new(0.40, false))
        );
    }
}
