//! The feel stage: from what the car does to the steering to a force for the wheel's motor.
//! Pure code (no Bevy, no HID, no clocks), the same on every system.

use serde_json::{json, Value};

/// Largest force we ever command (fraction of the motor's full force).
pub const HARD_CAP: f32 = 0.85;
/// Peak motor torque of a G29 [Nm] (sets the torque scale).
pub const MOTOR_NM: f32 = 2.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FfbSettings {
    /// On (only after the direction test has been confirmed).
    pub enabled: bool,
    /// Direction confirmed with the Test pulses.
    pub confirmed: bool,
    /// Overall strength 0..1.
    pub strength: f32,
    /// Torque gain: motor fraction = torque [Nm] * gain / 2.1 Nm before the soft clip.
    pub gain: f32,
    /// Damping [full scale per rad/s of wheel speed].
    pub damping: f32,
    /// Smallest non-zero force (motor deadband compensation), 0..0.3.
    pub min_force: f32,
    /// Flip the force direction (set by the Test calibration).
    pub invert: bool,
    /// Slide rumble: peak amplitude of the vibration added while the rear axle slides,
    /// fraction of full motor force, 0..`RUMBLE_MAX` (0 = off).
    pub slide_rumble: f32,
}

impl Default for FfbSettings {
    fn default() -> Self {
        FfbSettings {
            enabled: false,
            confirmed: false,
            strength: 0.5,
            gain: 0.15,
            damping: 0.03,
            min_force: 0.0,
            invert: false,
            slide_rumble: 0.12,
        }
    }
}

impl FfbSettings {
    pub fn to_json(&self) -> Value {
        json!({"enabled": self.enabled, "confirmed": self.confirmed, "strength": self.strength, "gain": self.gain,
               "damping": self.damping, "min_force": self.min_force, "invert": self.invert,
               "slide_rumble": self.slide_rumble})
    }

    pub fn from_json(v: &Value) -> FfbSettings {
        let d = FfbSettings::default();
        let f = |k: &str, d: f32| {
            v.get(k)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(d)
        };
        let b = |k: &str, d: bool| v.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
        let confirmed = b("confirmed", d.confirmed);
        FfbSettings {
            enabled: b("enabled", d.enabled) && confirmed,
            confirmed,
            strength: f("strength", d.strength).clamp(0.0, 1.0),
            gain: f("gain", d.gain).clamp(0.0, 2.0),
            damping: f("damping", d.damping).clamp(0.0, 0.5),
            min_force: f("min_force", d.min_force).clamp(0.0, 0.3),
            invert: b("invert", d.invert),
            slide_rumble: f("slide_rumble", d.slide_rumble).clamp(0.0, RUMBLE_MAX),
        }
    }
}

/// Soft clip: linear up to the knee, then a tanh approach to 1 (detail near the limit
/// survives instead of flattening).
pub fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

/// What the car does to the steering this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FfbInput {
    /// Steering torque [Nm], positive pushes the wheel to the right (car frame).
    pub torque_nm: f32,
    /// Car speed [m/s].
    pub speed: f32,
    /// Steering position, −1..1 of lock (right positive).
    pub steer: f32,
    /// Steering-wheel speed [rad/s], right positive.
    pub wheel_rate: f32,
}

/// Target force, −1..1 of the motor, positive turns the wheel to the right. Driving: the
/// simulated steering torque, scaled and soft-clipped, plus damping. Near standstill: a
/// gentle centring with friction instead (tyre scrub there is noise, not feel).
pub fn target_force(i: &FfbInput, s: &FfbSettings) -> f32 {
    let drive = soft_clip(i.torque_nm * s.gain / MOTOR_NM);
    let park = -0.12 * i.steer - 0.08 * (i.wheel_rate * 2.0).tanh();
    let w = ((i.speed.abs() - 0.5) / 2.5).clamp(0.0, 1.0);
    let mut f = w * drive + (1.0 - w) * park - s.damping * i.wheel_rate;
    f = (f * s.strength).clamp(-HARD_CAP, HARD_CAP);
    if !f.is_finite() {
        return 0.0;
    }
    if f.abs() > 0.002 && s.min_force > 0.0 {
        f = f.signum() * (s.min_force + (1.0 - s.min_force) * f.abs()).min(HARD_CAP);
    }
    f
}

// ---- Slide rumble ----------------------------------------------------------------------
//
// A real driver feels the rear step out through the seat before the car has rotated far.
// The wheel is the only thing that touches a sim driver, so a rear slide adds a small
// vibration (25-35 Hz, growing with the slip) on top of the steering force. It is made on
// the writer thread (500 Hz loop), after the 35 Hz low-pass of the steering torque and
// after the slew limit, so neither smooths it away.

/// Largest slide-rumble setting (fraction of full motor force).
pub const RUMBLE_MAX: f32 = 0.3;
/// Mean rear slip angle where the rumble (and the HUD "SLIDE" tag) starts [deg].
pub const REAR_SLIDE_DEG: f32 = 7.0;
/// ... and where it reaches full amplitude [deg].
const REAR_SLIDE_FULL_DEG: f32 = 15.0;
/// Mean rear slip ratio where the rumble starts / is full (wheelspin or lock-up).
const REAR_KAPPA_FROM: f32 = 0.25;
const REAR_KAPPA_FULL: f32 = 0.6;
/// Horizontal speed where the rumble starts / is allowed in full [m/s].
const RUMBLE_SPEED_FROM: f32 = 2.0;
const RUMBLE_SPEED_FULL: f32 = 4.0;
/// Rumble frequency at the onset and at full slide [Hz].
pub const RUMBLE_HZ: (f32, f32) = (25.0, 35.0);

/// Mean slip angle [rad] and mean slip ratio of the rear axle.
pub fn rear_slip(t: &m7_physics::Telemetry) -> (f32, f32) {
    let w = &t.wheels;
    (
        0.5 * (w[2].alpha + w[3].alpha) as f32,
        0.5 * (w[2].kappa + w[3].kappa) as f32,
    )
}

/// Rear slide -> (amplitude, frequency [Hz]) of the rumble. `speed` is the car's
/// horizontal speed [m/s]; `setting` the peak amplitude from the settings. Zero below the
/// thresholds, when stopped, or for non-finite input.
pub fn slide_rumble(rear_alpha: f32, rear_kappa: f32, speed: f32, setting: f32) -> (f32, f32) {
    if !(rear_alpha.is_finite() && rear_kappa.is_finite() && speed.is_finite()) {
        return (0.0, RUMBLE_HZ.0);
    }
    let a =
        (rear_alpha.abs().to_degrees() - REAR_SLIDE_DEG) / (REAR_SLIDE_FULL_DEG - REAR_SLIDE_DEG);
    let k = (rear_kappa.abs() - REAR_KAPPA_FROM) / (REAR_KAPPA_FULL - REAR_KAPPA_FROM);
    let x = a.max(k).clamp(0.0, 1.0);
    let gate = ((speed.abs() - RUMBLE_SPEED_FROM) / (RUMBLE_SPEED_FULL - RUMBLE_SPEED_FROM))
        .clamp(0.0, 1.0);
    // sqrt: clearly there soon after the onset, then growing more slowly.
    let amp = setting.clamp(0.0, RUMBLE_MAX) * x.sqrt() * gate;
    (amp, RUMBLE_HZ.0 + (RUMBLE_HZ.1 - RUMBLE_HZ.0) * x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_clip_and_scaling() {
        assert_eq!(soft_clip(0.3), 0.3);
        assert_eq!(soft_clip(-0.6), -0.6);
        assert!(soft_clip(0.9) > 0.8 && soft_clip(0.9) < 0.9);
        assert!(soft_clip(10.0) <= 1.0 && soft_clip(10.0) > 0.99);
        assert!(
            soft_clip(1.5) > soft_clip(1.2),
            "still rising near the limit"
        );
        let s = FfbSettings {
            strength: 1.0,
            gain: 0.3,
            damping: 0.0,
            ..Default::default()
        };
        let at = |nm: f32| {
            target_force(
                &FfbInput {
                    torque_nm: nm,
                    speed: 15.0,
                    ..Default::default()
                },
                &s,
            )
        };
        // Aligning torque: car steered right -> torque negative -> wheel pulled left.
        assert!(
            (at(-2.1) + 0.3).abs() < 1e-6,
            "2.1 Nm * 0.3 gain = 0.3 of the motor"
        );
        assert!(
            at(4.0) > 0.0,
            "a reversed torque (tail out) pulls the other way"
        );
        assert!(at(100.0) <= HARD_CAP && at(-100.0) >= -HARD_CAP);
        let half = target_force(
            &FfbInput {
                torque_nm: -2.1,
                speed: 15.0,
                ..Default::default()
            },
            &FfbSettings {
                strength: 0.5,
                gain: 0.3,
                damping: 0.0,
                ..Default::default()
            },
        );
        assert!((half + 0.15).abs() < 1e-6);
        // Damping opposes the wheel's motion.
        let d = target_force(
            &FfbInput {
                speed: 15.0,
                wheel_rate: 2.0,
                ..Default::default()
            },
            &FfbSettings {
                strength: 1.0,
                damping: 0.05,
                ..Default::default()
            },
        );
        assert!((d + 0.1).abs() < 1e-6);
        // Parked: gentle centring, no raw torque noise.
        let p = target_force(
            &FfbInput {
                torque_nm: 30.0,
                speed: 0.0,
                steer: 0.5,
                ..Default::default()
            },
            &s,
        );
        assert!(p < 0.0 && p > -0.1);
        // Min force lifts small forces past the deadband.
        let m = target_force(
            &FfbInput {
                torque_nm: 0.07,
                speed: 15.0,
                ..Default::default()
            },
            &FfbSettings {
                strength: 1.0,
                damping: 0.0,
                min_force: 0.05,
                ..Default::default()
            },
        );
        assert!(m > 0.05 && m < 0.07);
    }

    #[test]
    fn settings_json_round_trip() {
        let s = FfbSettings {
            enabled: true,
            confirmed: true,
            strength: 0.7,
            gain: 0.45,
            damping: 0.1,
            min_force: 0.04,
            invert: true,
            slide_rumble: 0.2,
        };
        assert_eq!(FfbSettings::from_json(&s.to_json()), s);
        // Files from before the slide rumble existed get the default; out of range is clamped.
        let old = json!({"enabled": true, "confirmed": true, "strength": 0.7, "gain": 0.45, "damping": 0.1, "min_force": 0.04, "invert": true});
        assert_eq!(
            FfbSettings::from_json(&old).slide_rumble,
            FfbSettings::default().slide_rumble
        );
        assert!((FfbSettings::default().slide_rumble - 0.12).abs() < 1e-6);
        assert_eq!(
            FfbSettings::from_json(&json!({"slide_rumble": 5.0})).slide_rumble,
            RUMBLE_MAX
        );
        assert_eq!(
            FfbSettings::from_json(&json!({"slide_rumble": 0.0})).slide_rumble,
            0.0
        );
        // Enabled without confirmation is not honoured.
        let v = json!({"enabled": true, "confirmed": false});
        assert!(!FfbSettings::from_json(&v).enabled);
        assert_eq!(FfbSettings::from_json(&json!({})), FfbSettings::default());
    }

    #[test]
    fn slide_rumble_thresholds_and_cap() {
        let d = |x: f32| x.to_radians();
        // Normal cornering (5 deg rear slip, small kappa): nothing.
        assert_eq!(slide_rumble(d(5.0), 0.05, 15.0, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(-6.9), 0.2, 15.0, 0.12).0, 0.0);
        // Beyond 7 deg either way: on, growing with slip, capped at the setting.
        let a8 = slide_rumble(d(8.0), 0.0, 15.0, 0.12).0;
        let a12 = slide_rumble(d(-12.0), 0.0, 15.0, 0.12).0;
        let a30 = slide_rumble(d(30.0), 0.0, 15.0, 0.12).0;
        assert!(a8 > 0.02 && a8 < a12 && a12 < a30, "{a8} {a12} {a30}");
        assert!((a30 - 0.12).abs() < 1e-6);
        // Wheelspin past 0.25 also triggers it.
        assert!(slide_rumble(0.0, 0.4, 15.0, 0.12).0 > 0.05);
        assert!(slide_rumble(0.0, -0.4, 15.0, 0.12).0 > 0.05, "rear lock-up");
        // Stationary / slow: nothing; setting 0: off; setting is capped at RUMBLE_MAX.
        assert_eq!(slide_rumble(d(30.0), 1.0, 0.0, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 1.0, 1.9, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 0.0, 15.0, 0.0).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 0.0, 15.0, 9.0).0, RUMBLE_MAX);
        assert_eq!(slide_rumble(f32::NAN, 0.0, 15.0, 0.12).0, 0.0);
        // Frequency 25-35 Hz.
        let (_, f0) = slide_rumble(d(8.0), 0.0, 15.0, 0.12);
        let (_, f1) = slide_rumble(d(40.0), 0.0, 15.0, 0.12);
        assert!(f0 >= 25.0 && f0 < 27.0 && (f1 - 35.0).abs() < 1e-4);
    }
}
