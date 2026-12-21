//! A device that only records what it is sent: the writer's tests and the trace replay.

use super::device::{Caps, FfbDevice};
use std::sync::{Arc, Mutex};

/// One call, in the order it came.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    Force(f32),
    Range(u16),
    Autocentre(bool),
    Stop,
}

/// What the fake has been sent; shared with the test that drives it.
#[derive(Clone, Debug, Default)]
pub struct Log {
    pub calls: Vec<Call>,
    /// Fail the next write (then work again).
    pub fail_next: bool,
}

impl Log {
    /// The forces, in order.
    #[cfg(test)]
    pub fn forces(&self) -> Vec<f32> {
        self.calls
            .iter()
            .filter_map(|c| match c {
                Call::Force(f) => Some(*f),
                _ => None,
            })
            .collect()
    }
}

pub struct Fake {
    pub caps: Caps,
    pub log: Arc<Mutex<Log>>,
}

impl Fake {
    /// A fake with the given peak torque, a range command and a centring spring.
    pub fn new(peak_nm: f32) -> Fake {
        Fake {
            caps: Caps {
                description: "fake wheel (records what it is sent)".into(),
                key: "fake".into(),
                peak_nm,
                constant_force: true,
                range: true,
                autocentre: true,
            },
            log: Arc::new(Mutex::new(Log::default())),
        }
    }

    fn call(&mut self, c: Call) -> Result<bool, String> {
        let mut l = self.log.lock().map_err(|e| e.to_string())?;
        if l.fail_next {
            l.fail_next = false;
            return Err("fake write failure".into());
        }
        l.calls.push(c);
        Ok(true)
    }
}

impl FfbDevice for Fake {
    fn caps(&self) -> Caps {
        self.caps.clone()
    }
    fn set_force(&mut self, right: f32) -> Result<bool, String> {
        self.call(Call::Force(right))
    }
    fn set_range(&mut self, deg: u16) -> Result<bool, String> {
        self.call(Call::Range(deg))
    }
    fn set_autocentre(&mut self, on: bool) -> Result<bool, String> {
        self.call(Call::Autocentre(on))
    }
    fn stop(&mut self) -> Result<bool, String> {
        self.call(Call::Stop)
    }
}
