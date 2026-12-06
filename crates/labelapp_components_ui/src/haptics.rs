use std::sync::atomic::{AtomicBool, Ordering};

/// Magic Trackpad tactile feedback pattern mapped to AppKit `NSHapticFeedbackPattern`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HapticPattern {
    /// General confirmation (toggles, print queued/finished, template saved).
    Generic,
    /// Detent or alignment snap (zoom ticks, font/preset selection, block reorder, force click).
    Alignment,
    /// Discrete step transition (stepper +/-, slider tick change, batch/block stepping).
    LevelChange,
}

static HAPTICS_ENABLED: AtomicBool = AtomicBool::new(true);

/// Enable or disable Magic Trackpad haptic feedback globally.
pub fn set_haptics_enabled(enabled: bool) {
    HAPTICS_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Returns whether Magic Trackpad haptic feedback is currently enabled.
pub fn haptics_enabled() -> bool {
    HAPTICS_ENABLED.load(Ordering::Relaxed)
}

/// Trigger Magic Trackpad haptic feedback if enabled.
///
/// Returns `true` when feedback was requested (and enabled), `false` when suppressed.
pub fn perform_haptic(pattern: HapticPattern) -> bool {
    if !haptics_enabled() {
        return false;
    }

    #[cfg(all(target_os = "macos", not(test)))]
    {
        use objc2_app_kit::{
            NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
            NSHapticFeedbackPerformer as _,
        };

        let ns_pattern = match pattern {
            HapticPattern::Generic => NSHapticFeedbackPattern::Generic,
            HapticPattern::Alignment => NSHapticFeedbackPattern::Alignment,
            HapticPattern::LevelChange => NSHapticFeedbackPattern::LevelChange,
        };
        let performer = NSHapticFeedbackManager::defaultPerformer();
        performer.performFeedbackPattern_performanceTime(
            ns_pattern,
            NSHapticFeedbackPerformanceTime::Now,
        );
    }

    #[cfg(not(all(target_os = "macos", not(test))))]
    let _ = pattern;

    true
}

#[cfg(test)]
mod tests {
    use super::{HapticPattern, haptics_enabled, perform_haptic, set_haptics_enabled};

    #[test]
    fn respects_haptics_enabled_toggle() {
        set_haptics_enabled(false);
        assert!(!haptics_enabled());
        assert!(!perform_haptic(HapticPattern::Alignment));

        set_haptics_enabled(true);
        assert!(haptics_enabled());
        assert!(perform_haptic(HapticPattern::Generic));
        assert!(perform_haptic(HapticPattern::Alignment));
        assert!(perform_haptic(HapticPattern::LevelChange));
    }
}
