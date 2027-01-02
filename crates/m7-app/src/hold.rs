//! A car held off the road for some seconds: after a reset in a race (`RESET`), the one penalty it costs.
//!
//! The car is put down where it comes back (`Sim::teleport_level`), so the cameras show the place, and is then
//! held there (`Sim::hold`): it takes no step, it touches nothing and nothing touches it, it is not drawn and not
//! heard, and its pedals, steering, gears and the reset key do nothing. The simulation goes on, and a run's clock with it. At the end the
//! car stands there, stopped (`Sim::tick`). The time is the simulation's, so a pause holds the count too. A car put
//! down anywhere else (back to the start, a restart, a jump, another car) is held no longer.

use crate::sim::DT;

/// Why a car is held and for how long, as the card says it (`run_hud`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// How long [s].
    pub s: f64,
    /// Over the count, and under it.
    pub title: &'static str,
    pub why: &'static str,
}

/// The reset key in a race while its clock runs (a choice).
pub const RESET: Hold = Hold { s: 3.0, title: "Back on the road in", why: "reset" };

/// A hold under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub hold: Hold,
    pub from: u64,
    /// The tick in which the car stands there again.
    pub until: u64,
}

impl Held {
    pub fn from(hold: Hold, ticks: u64) -> Held {
        Held { hold, from: ticks, until: ticks + (hold.s / DT).round() as u64 }
    }

    /// Whether the car is off the road at `t` [s of simulation]: for a replay.
    pub fn at(&self, t: f64) -> bool {
        (self.from as f64 * DT..self.until as f64 * DT).contains(&t)
    }

    /// The seconds still to wait at `ticks`, counted down in whole ones: 3, 2, 1; 0 once it is over.
    pub fn count(&self, ticks: u64) -> u64 {
        let second = (1.0 / DT).round() as u64;
        self.until.saturating_sub(ticks).div_ceil(second)
    }
}

#[cfg(test)]
#[path = "hold_tests.rs"]
mod tests;
