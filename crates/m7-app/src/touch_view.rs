//! The touch layer in Bevy: on iOS or with `--touch` it reads the touch events into the
//! finger tracking of `touch` and leaves this frame's `TouchFrame` for `gather_input`.
//! Everywhere else it only inserts its resources, switched off, and runs no system.

use crate::touch::{gate, layout, Insets, Phase, TouchControls, TouchFrame, TouchLayout};
use crate::UiFlags;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;

/// The touch layer's switches and where its controls are.
// (`visible`, `insets` and `scale` are read by the overlay and the HUD fit, which come with
// the overlay.)
#[allow(dead_code)]
#[derive(Resource)]
pub struct TouchMode {
    /// On iOS or with `--touch`.
    pub enabled: bool,
    /// The overlay shows.
    pub visible: bool,
    /// Safe-area insets [pt].
    pub insets: Insets,
    /// The controls on the current screen.
    pub layout: TouchLayout,
    /// HUD scale on the touch layer (1 on the PC).
    pub scale: f32,
}

/// What touch asks of the car this frame (read by `gather_input`).
#[derive(Resource, Default)]
pub struct TouchFrameRes(pub TouchFrame);

/// The fingers on the screen.
#[derive(Resource, Default)]
pub struct TouchState(pub TouchControls);

pub struct TouchPlugin {
    /// `--touch`: the touch layer off the device.
    pub forced: bool,
}

/// The screen the layout starts from until the window reports its own [pt]: the iPad Air
/// 11-inch in landscape, 1180 x 820 pt (Apple's published screen size).
const START_SCREEN: Vec2 = Vec2::new(1180.0, 820.0);

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        let enabled = cfg!(target_os = "ios") || self.forced;
        // Off the device the estimated iPad insets stand in; the device reads its own.
        let insets = if cfg!(target_os = "ios") {
            Insets::default()
        } else {
            crate::touch::IPAD_LANDSCAPE_INSETS
        };
        app.insert_resource(TouchMode {
            enabled,
            // Touch is the iPad's own input: the overlay shows from the start.
            visible: enabled,
            insets,
            layout: layout(START_SCREEN, insets),
            scale: 1.0,
        })
        .init_resource::<TouchFrameRes>()
        .init_resource::<TouchState>();
        if enabled {
            app.add_systems(
                Update,
                track_touches
                    .in_set(crate::Stage::Input)
                    .before(crate::input::gather_input),
            );
        }
    }
}

/// Feeds this frame's touch events to the finger tracking and leaves the result in
/// `TouchFrameRes`. Reads the events rather than `Touches`, so a touch that starts and
/// ends within one frame is still seen (a tap on a button).
pub fn track_touches(
    mut events: MessageReader<TouchInput>,
    mut state: ResMut<TouchState>,
    mut frame: ResMut<TouchFrameRes>,
    mode: Res<TouchMode>,
    flags: Res<UiFlags>,
) {
    let g = gate(false, flags.help, flags.paused);
    state.0.set_gate(g);
    for e in events.read() {
        let phase = match e.phase {
            TouchPhase::Started => Phase::Start,
            TouchPhase::Moved => Phase::Move,
            // A touch the system takes away (Control Center, a call) lets go like a lift.
            TouchPhase::Ended | TouchPhase::Canceled => Phase::End,
        };
        // (Bevy's touch positions are logical pixels, which are points on iOS.)
        state.0.event(e.id, phase, e.position, &mode.layout, g);
    }
    let mut f = state.0.frame(&mode.layout);
    f.enabled = mode.enabled;
    frame.0 = f;
}
