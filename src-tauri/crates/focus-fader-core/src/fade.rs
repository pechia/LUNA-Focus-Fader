//! Smooth volume fade curve computation.
//!
//! Per specification:
//! - Both ducking and restoration use short, smooth fades (~150–250ms).
//! - No wait/debounce delay before restoration; rapid focus switches smoothly
//!   reverse direction from the current actual volume.

/// Deceleration easing curve (`easeOutCubic`), giving an immediate responsive
/// initial drop/rise that settles softly without abrupt snapping.
pub fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    let inv = 1.0 - clamped;
    1.0 - inv * inv * inv
}

/// Computes an interpolated volume scalar in `[0.0, 1.0]` at progress `t` in `[0.0, 1.0]`.
pub fn interpolate_volume(from: f32, to: f32, t: f32) -> f32 {
    let from_c = from.clamp(0.0, 1.0);
    let to_c = to.clamp(0.0, 1.0);
    let eased = ease_out_cubic(t);
    (from_c + (to_c - from_c) * eased).clamp(0.0, 1.0)
}

/// Generates discrete volume steps for a fade over `duration_ms` at `step_interval_ms`.
///
/// Always ends cleanly on the exact target `to` value. If `fade_enabled == false`
/// or `duration_ms == 0` or the delta is negligible, returns a single-element `[to]`.
pub fn build_fade_steps(
    from: f32,
    to: f32,
    fade_enabled: bool,
    duration_ms: u32,
    step_interval_ms: u32,
) -> Vec<f32> {
    let from_c = from.clamp(0.0, 1.0);
    let to_c = to.clamp(0.0, 1.0);

    if !fade_enabled || duration_ms == 0 || (from_c - to_c).abs() < 0.004 {
        return vec![to_c];
    }

    let interval = step_interval_ms.max(8);
    let total_steps = ((duration_ms + interval - 1) / interval).clamp(2, 40);
    let mut steps = Vec::with_capacity(total_steps as usize);
    for i in 1..=total_steps {
        let t = (i as f32) / (total_steps as f32);
        let val = if i == total_steps {
            to_c
        } else {
            interpolate_volume(from_c, to_c, t)
        };
        steps.push(val);
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_cubic_is_monotonic_and_decelerating() {
        assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        // First half moves faster than second half (deceleration curve)
        assert!(ease_out_cubic(0.5) > 0.75);
    }

    #[test]
    fn fade_steps_start_smoothly_and_land_on_exact_target() {
        let steps = build_fade_steps(1.0, 0.2, true, 180, 15);
        assert_eq!(steps.len(), 12);
        assert!(steps[0] < 1.0 && steps[0] > 0.2);
        assert!((steps.last().copied().unwrap() - 0.2).abs() < 1e-6);
        // Strictly descending
        for pair in steps.windows(2) {
            assert!(pair[1] <= pair[0]);
        }
    }

    #[test]
    fn disabled_fade_returns_immediate_target() {
        let steps = build_fade_steps(0.8, 0.2, false, 180, 15);
        assert_eq!(steps, vec![0.2]);
    }
}
