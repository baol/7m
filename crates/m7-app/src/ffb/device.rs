//! What the writer needs from a force-feedback wheel, whatever carries the force to it
//! (raw HID reports today; a system's own force-feedback interface later).

/// What a device is and what it can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Caps {
    /// Shown to the player ("G29 (046d:c24f, G29 Driving Force Racing Wheel)").
    pub description: String,
    /// Settings key in `controls.json` ("046d:c24f").
    pub key: String,
    /// The motor's peak torque [Nm]: the force scale (motor fraction 1.0 = this torque).
    pub peak_nm: f32,
    /// Takes a constant force (the steering force).
    pub constant_force: bool,
    /// Takes a rotation range command.
    pub range: bool,
    /// Has a firmware centring spring that can be switched off and on.
    pub autocentre: bool,
}

/// A force-feedback wheel. Every call returns `Ok(true)` when something was written to the
/// device, `Ok(false)` when nothing needed writing, `Err` when the write failed (the writer
/// then drops the device and looks for it again).
pub trait FfbDevice: Send {
    fn caps(&self) -> Caps;
    /// Constant force, −1..1 of the motor, positive turns the wheel to the right. The
    /// direction calibration (invert) is applied before this call.
    fn set_force(&mut self, right: f32) -> Result<bool, String>;
    /// Rotation range, lock to lock [deg].
    fn set_range(&mut self, deg: u16) -> Result<bool, String>;
    /// The firmware centring spring on or off.
    fn set_autocentre(&mut self, on: bool) -> Result<bool, String>;
    /// No force at all.
    fn stop(&mut self) -> Result<bool, String>;
}
