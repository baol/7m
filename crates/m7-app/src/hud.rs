//! HUD in Bevy UI: speedometer and rev counter (twin dials, with the gear), g-g dot, tyre-load bars tinted by
//! slip, frame twist, pedal and steering bars, status line, FPS / physics-rate readout and
//! the live-tuning toasts and the replay tag (the key help is `help`).

use crate::car_view::ViewSettings;
use crate::{PhysRate, SimRes, UiFlags};
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            Update,
            (respawn_dials, update_hud, update_panel, update_control_hud)
                .chain()
                .in_set(crate::Stage::Hud),
        );
    }
}

// (The dials' scales come from the car: `cars::CarKind::dials`.)
/// Underbody ground force shown as "SCRAPE" [N].
const SCRAPE_N: f64 = 150.0;
/// Speed above which a rear slide is shown as "SLIDE" [m/s] (15 km/h).
const SLIDE_SPEED: f32 = 15.0 / 3.6;

/// "SLIDE" tag: mean rear slip angle [rad] beyond `ffb::REAR_SLIDE_DEG` above 15 km/h.
pub fn rear_sliding(rear_alpha: f32, speed_h: f32) -> bool {
    speed_h > SLIDE_SPEED && rear_alpha.abs().to_degrees() > crate::ffb::REAR_SLIDE_DEG
}
const PANEL: Color = Color::srgba(0.05, 0.06, 0.10, 0.72);

/// The HUD's four root nodes, for the touch layer to place or hide (`touch_view::fit_hud`);
/// nothing reads it on the PC.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudRoot {
    /// Speedometer and rev counter, bottom left.
    Dials,
    /// Pedal and steering bars, bottom centre.
    Centre,
    /// g-g diagram, tyre loads and frame twist, bottom right.
    Gg,
    /// Status line, fps, toasts and tags, along the top.
    TopBar,
}

#[derive(Component)]
struct Needle;
#[derive(Component)]
struct GearText;
#[derive(Component)]
struct SpeedText;
#[derive(Component)]
struct RpmText;
#[derive(Component)]
struct GgDot;
#[derive(Component)]
struct TyreBar(usize);
#[derive(Component)]
enum PedalBar {
    Throttle,
    Brake,
    Handbrake,
}
#[derive(Component)]
struct SteerBar;
#[derive(Component)]
struct TwistText;
/// The g-g diagram's numbers under it.
#[derive(Component)]
struct GgText;
/// The ground under tyre `i`, under its bar.
#[derive(Component)]
struct GroundText(usize);
/// The body slip angle and the yaw rate.
#[derive(Component)]
struct DriftText;
#[derive(Component)]
struct FpsText;
#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct ToastText;
#[derive(Component)]
struct McpText;
#[derive(Component)]
struct ReplayTag;
/// Where the timed run's readout goes (`run_hud` draws it, in egui, with its top at this
/// node's): an empty node in the top bar's column, under the toasts. The circuit, the yard
/// and the coast road.
#[derive(Component)]
pub struct RunSlot;


fn text(s: &str, size: f32, colour: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(s),
        TextFont {
            font_size: size.into(),
            ..default()
        },
        TextColor(colour),
    )
}

/// A full-width bar through the dial centre, rotated; the coloured child sits at its left
/// end, so rotating the bar moves the mark around the dial.
fn dial_spoke(
    p: &mut ChildSpawnerCommands,
    angle_deg: f32,
    len_pct: f32,
    thick: f32,
    colour: Color,
) -> Entity {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: px(thick),
            top: Val::Px((DIAL - 6.0) * 0.5 - thick * 0.5),
            left: px(0),
            ..default()
        },
        UiTransform::from_rotation(Rot2::degrees(angle_deg)),
    ))
    .with_children(|c| {
        c.spawn((
            Node {
                width: percent(len_pct),
                height: percent(100),
                ..default()
            },
            BackgroundColor(colour),
        ));
    })
    .id()
}

fn rpm_angle(rpm: f32, d: &crate::cars::Dials) -> f32 {
    -45.0 + 270.0 * (rpm / d.tacho_max).clamp(0.0, 1.0)
}

fn speed_angle(kmh: f32, d: &crate::cars::Dials) -> f32 {
    -45.0 + 270.0 * (kmh / d.speedo_max).clamp(0.0, 1.0)
}

/// The panel that holds the two dials (respawned for another car's scales).
#[derive(Component)]
struct DialPanel;

/// A car change: the dials again with that car's scales.
fn respawn_dials(
    mut commands: Commands,
    sim: Res<SimRes>,
    mut shown: Local<Option<u32>>,
    q: Query<Entity, With<DialPanel>>,
) {
    let gen = sim.0.car_gen;
    if *shown == Some(gen) {
        return;
    }
    let first = shown.is_none();
    *shown = Some(gen);
    // (The panel is spawned with the start car's dials.)
    if first && sim.0.kind == crate::cars::CarKind::default() {
        return;
    }
    let d = sim.0.kind.dials();
    for e in &q {
        commands.entity(e).despawn_related::<Children>();
        commands.entity(e).with_children(|p| spawn_dials(p, &d));
    }
}

/// Gauge diameter [px], rim included (3 px each side).
const DIAL: f32 = 180.0;

/// One round gauge in the classic style: black face, light rim, white ticks and numbers
/// on a 270 deg sweep, a red sector from `red_from`. Returns the face, for the needle and
/// the read-outs.
#[allow(clippy::too_many_arguments)]
fn gauge(
    p: &mut ChildSpawnerCommands,
    max: f32,
    minor: f32,
    major: f32,
    number: impl Fn(f32) -> String,
    red_from: Option<f32>,
    unit: &str,
    marker: impl Component,
) -> Entity {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    let angle = |v: f32| -45.0 + 270.0 * (v / max).clamp(0.0, 1.0);
    let mut face = p.spawn((
        Node {
            width: px(DIAL),
            height: px(DIAL),
            border: UiRect::all(px(3)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::srgb(0.035, 0.037, 0.05)),
        BorderColor::all(Color::srgb(0.62, 0.64, 0.70)),
    ));
    face.with_children(|d| {
        if let Some(red) = red_from {
            let mut r = red;
            while r <= max {
                dial_spoke(d, angle(r), 12.0, 5.0, Color::srgb(0.95, 0.15, 0.1));
                r += max / 80.0;
            }
        }
        let n = (max / minor).round() as i32;
        for k in 0..=n {
            let v = k as f32 * minor;
            let is_major = (v / major).fract().abs() < 1e-3;
            let col = if red_from.is_some_and(|r| v >= r) { Color::srgb(1.0, 0.3, 0.2) } else { white };
            dial_spoke(
                d,
                angle(v),
                if is_major { 10.0 } else { 6.0 },
                if is_major { 3.0 } else { 2.0 },
                col,
            );
        }
        // Numbers on a ring inside the ticks.
        let m = (max / major).round() as i32;
        for k in 0..=m {
            let v = k as f32 * major;
            let label = number(v);
            let a = angle(v).to_radians();
            // Angle measured clockwise from 9 o'clock (the face is 174 px inside the rim).
            let (x, y) = (87.0 - 60.0 * a.cos(), 87.0 - 60.0 * a.sin());
            let w = 8.4 * label.len() as f32;
            d.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x - w * 0.5),
                    top: px(y - 9.0),
                    ..default()
                },
                text(&label, 14.0, white),
            ));
        }
        // Unit, under the hub.
        d.spawn(Node {
            position_type: PositionType::Absolute,
            top: px(54),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|t| {
            t.spawn(text(unit, 11.0, dim));
        });
    });
    let id = face.id();
    p.commands().entity(id).insert(marker);
    id
}

#[derive(Component)]
struct Tacho;
#[derive(Component)]
struct Speedo;
#[derive(Component)]
struct SpeedNeedle;

fn spawn_hud(
    mut commands: Commands,
    minimap: Option<Res<crate::minimap::MinimapImage>>,
    mut images: ResMut<Assets<Image>>,
) {
    let needle = images.add(crate::minimap::needle_image());
    // Bottom-left: speedometer and rev counter side by side, as on the car's dash (the
    // start car's scales, the roadster's; `respawn_dials` changes them with the car).
    let dials = crate::cars::CarKind::default().dials();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16),
                bottom: px(16),
                padding: UiRect::all(px(10)),
                column_gap: px(10),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            DialPanel,
            HudRoot::Dials,
        ))
        .with_children(|p| spawn_dials(p, &dials));
    spawn_rest(&mut commands, minimap.as_deref(), &needle);
}

/// The speedometer and the rev counter with a car's scales.
fn spawn_dials(p: &mut ChildSpawnerCommands, dials: &crate::cars::Dials) {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    let needle_col = Color::srgb(1.0, 0.55, 0.05);
    {
        {
            let minor = dials.speedo_major / 4.0;
            let speedo = gauge(p, dials.speedo_max, minor, dials.speedo_major, |v| format!("{v:.0}"), None, "km/h", Speedo);
            p.commands().entity(speedo).with_children(|d| {
                let n = dial_spoke(d, speed_angle(0.0, dials), 48.0, 4.0, needle_col);
                d.commands().entity(n).insert(SpeedNeedle);
                // Digital read-out at the bottom of the face.
                d.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: px(122),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|t| {
                    t.spawn((text("0", 22.0, white), SpeedText));
                });
            });
            let tacho = gauge(
                p,
                dials.tacho_max,
                500.0,
                1000.0,
                |v| format!("{:.0}", v / 1000.0),
                Some(dials.redline),
                "rpm x1000",
                Tacho,
            );
            p.commands().entity(tacho).with_children(|d| {
                let n = dial_spoke(d, rpm_angle(0.0, dials), 48.0, 4.0, needle_col);
                d.commands().entity(n).insert(Needle);
                // Gear in the middle of the bottom gap, rpm under it.
                d.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: px(112),
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|t| {
                    t.spawn((text("1", 28.0, Color::srgb(1.0, 0.85, 0.2)), GearText));
                    t.spawn((text("0 rpm", 11.0, dim), RpmText));
                });
            });
        }
    }
}

fn spawn_rest(commands: &mut Commands, minimap: Option<&crate::minimap::MinimapImage>, needle: &Handle<Image>) {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    // Bottom-centre: pedals and steering.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(16),
                left: percent(50),
                margin: UiRect::left(px(-120)),
                width: px(240),
                padding: UiRect::all(px(10)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Centre,
        ))
        .with_children(|p| {
            p.spawn(Node {
                height: px(90),
                column_gap: px(14),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|row| {
                for (kind, col, label) in [
                    (PedalBar::Throttle, Color::srgb(0.2, 0.9, 0.3), "THR"),
                    (PedalBar::Brake, Color::srgb(0.95, 0.2, 0.15), "BRK"),
                    (PedalBar::Handbrake, Color::srgb(1.0, 0.6, 0.1), "HB"),
                ] {
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: px(2),
                        ..default()
                    })
                    .with_children(|col_node| {
                        col_node
                            .spawn((
                                Node {
                                    width: px(22),
                                    height: px(70),
                                    justify_content: JustifyContent::FlexEnd,
                                    flex_direction: FlexDirection::Column,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.15, 0.16, 0.22)),
                            ))
                            .with_children(|bar| {
                                bar.spawn((
                                    Node {
                                        width: percent(100),
                                        height: percent(0),
                                        ..default()
                                    },
                                    BackgroundColor(col),
                                    kind,
                                ));
                            });
                        col_node.spawn(text(label, 11.0, Color::srgb(0.7, 0.72, 0.8)));
                    });
                }
            });
            // Steering bar: centre marker and a fill from the centre.
            p.spawn((
                Node {
                    width: percent(100),
                    height: px(12),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.15, 0.16, 0.22)),
            ))
            .with_children(|b| {
                b.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50),
                        width: percent(0),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.3, 0.7, 1.0)),
                    SteerBar,
                ));
                b.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50),
                        width: px(2),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                ));
            });
            p.spawn((
                text("steer", 11.0, Color::srgb(0.7, 0.72, 0.8)),
                Node {
                    align_self: AlignSelf::Center,
                    ..default()
                },
            ));
        });

    // Bottom-right: g-g diagram, tyre loads, frame twist.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(16),
                bottom: px(16),
                padding: UiRect::all(px(10)),
                column_gap: px(14),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Gg,
        ))
        .with_children(|p| {
            // g-g: ±1.5 g, rings at 0.5 / 1.0 g.
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(4),
                ..default()
            })
            .with_children(|c| {
                c.spawn((
                    Node {
                        width: px(130),
                        height: px(130),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.10, 0.11, 0.16)),
                ))
                .with_children(|g| {
                    for (r, a) in [(1.0 / 1.5, 0.5), (0.5 / 1.5, 0.3)] {
                        let size = 130.0 * r;
                        g.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(65.0 - size * 0.5),
                                top: px(65.0 - size * 0.5),
                                width: px(size),
                                height: px(size),
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.8, 0.85, 1.0, a)),
                        ));
                    }
                    g.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(64),
                            top: px(0),
                            width: px(1),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.25)),
                    ));
                    g.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            top: px(64),
                            left: px(0),
                            height: px(1),
                            width: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.25)),
                    ));
                    g.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(59),
                            top: px(59),
                            width: px(12),
                            height: px(12),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(1.0, 0.85, 0.1)),
                        GgDot,
                    ));
                });
                c.spawn((text("lat +0.00  long +0.00 g", 11.0, dim), GgText));
            });
            // Tyre loads in car layout.
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|c| {
                for row in [[0usize, 1], [2, 3]] {
                    c.spawn(Node {
                        column_gap: px(6),
                        ..default()
                    })
                    .with_children(|r| {
                        for i in row {
                            r.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|cell| {
                                cell.spawn((
                                    Node {
                                        width: px(20),
                                        height: px(46),
                                        justify_content: JustifyContent::FlexEnd,
                                        flex_direction: FlexDirection::Column,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.15, 0.16, 0.22)),
                                ))
                                .with_children(|bar| {
                                    bar.spawn((
                                        Node {
                                            width: percent(100),
                                            height: percent(30),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.2, 0.9, 0.3)),
                                        TyreBar(i),
                                    ));
                                });
                                cell.spawn(text(["FL", "FR", "RL", "RR"][i], 11.0, dim));
                                cell.spawn((
                                    Node {
                                        min_width: px(50),
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    },
                                    text("", 10.0, dim),
                                    TextLayout::justify(Justify::Center),
                                    GroundText(i),
                                ));
                            });
                        }
                    });
                }
                c.spawn((text("drift +0 deg  yaw +0 deg/s", 12.0, white), DriftText));
                c.spawn((text("twist 0.00 deg", 12.0, white), TwistText));
            });
        });

    // The top bar is one column in the normal flow, so nothing in it can overlap whatever
    // the window width: the status line (left, wrapping if it must), the fps / physics
    // and road block (right, below it), the toasts (centred, below both) and the replay
    // tag. Under the fps block, out of the flow (the toasts and the timed run keep their
    // places), hang the minimap and the MCP tag.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(8),
                left: px(12),
                right: px(12),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            HudRoot::TopBar,
        ))
        .with_children(|bar| {
            bar.spawn((
                Node {
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                text("", 14.0, Color::srgb(0.1, 0.12, 0.2)),
                StatusText,
            ));
            bar.spawn(Node {
                align_self: AlignSelf::FlexEnd,
                ..default()
            })
            .with_children(|r| {
                r.spawn((
                    text("fps", 14.0, Color::srgb(0.1, 0.12, 0.2)),
                    TextLayout::justify(Justify::Right),
                    FpsText,
                ));
                r.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: percent(100),
                    right: px(0),
                    margin: UiRect::top(px(6)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: px(4),
                    ..default()
                })
                .with_children(|h| {
                    if let Some(img) = minimap {
                        // (side and visibility set by `minimap::follow`)
                        h.spawn((
                            Node {
                                padding: UiRect::all(px(3)),
                                border_radius: BorderRadius::all(px(8)),
                                display: Display::None,
                                ..default()
                            },
                            BackgroundColor(PANEL),
                            crate::minimap::MinimapFrame,
                        ))
                        .with_children(|f| {
                            f.spawn((
                                Node {
                                    width: percent(100),
                                    height: percent(100),
                                    border_radius: BorderRadius::all(px(5)),
                                    ..default()
                                },
                                ImageNode::new(img.0.clone()),
                                crate::minimap::MinimapView,
                            ));
                            // The compass in the bottom-right corner: a needle,
                            // red to the north (turned by `minimap::follow`).
                            let c = crate::minimap::COMPASS_SIZE;
                            f.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    right: px(6),
                                    bottom: px(6),
                                    width: px(c),
                                    height: px(c),
                                    border: UiRect::all(px(1)),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.05, 0.06, 0.10, 0.85)),
                                BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.35)),
                                children![(
                                    Node {
                                        width: percent(100),
                                        height: percent(100),
                                        ..default()
                                    },
                                    ImageNode::new(needle.clone()),
                                    UiTransform::default(),
                                    crate::minimap::MinimapCompass,
                                )],
                            ));
                        });
                    }
                    h.spawn((
                        Node {
                            padding: UiRect::axes(px(6), px(2)),
                            border_radius: BorderRadius::all(px(4)),
                            display: Display::None,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.15, 0.55, 0.25)),
                        McpText,
                        children![text("MCP", 12.0, Color::WHITE)],
                    ));
                });
            });
            bar.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(12), px(6)),
                        border_radius: BorderRadius::all(px(8)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    ToastText,
                ))
                .with_children(|t| {
                    t.spawn(text("", 16.0, Color::srgb(1.0, 0.85, 0.3)));
                });
            });
            // The timed run's place (circuit, yard, coast road), under the toasts: `run_hud` draws
            // there.
            bar.spawn((
                Node {
                    width: percent(100),
                    height: px(0),
                    ..default()
                },
                RunSlot,
            ));
            bar.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(14), px(5)),
                        border_radius: BorderRadius::all(px(6)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.75, 0.08, 0.06, 0.88)),
                    ReplayTag,
                ))
                .with_children(|t| {
                    t.spawn(text("REPLAY", 20.0, Color::WHITE));
                });
            });
        });
}

fn slip_colour(s: f32) -> Color {
    let s = s.clamp(0.0, 1.0);
    if s < 0.5 {
        let t = s / 0.5;
        Color::srgb(0.2 + 0.8 * t, 0.9, 0.3 - 0.2 * t)
    } else {
        let t = (s - 0.5) / 0.5;
        Color::srgb(1.0, 0.9 - 0.75 * t, 0.1)
    }
}

/// What the HUD shows: the live car, or the replayed snapshot while paused.
struct Shown {
    rpm: f32,
    gear: i32,
    speed_kmh: f32,
    twist: f32,
    lat_g: f32,
    long_g: f32,
    fz: [f32; 4],
    sliding: [f32; 4],
    thr: f32,
    brk: f32,
    hb: f32,
    steer: f32,
    slide: bool,
    contact: bool,
    scrape: bool,
    /// Body slip angle [deg] and yaw rate [deg/s].
    beta: f32,
    yaw: f32,
}

impl Shown {
    fn live(s: &crate::sim::Sim) -> Shown {
        let t = s.car.telemetry();
        let vel = s.car.velocity();
        let speed_h = (vel.x * vel.x + vel.z * vel.z).sqrt() as f32;
        Shown {
            rpm: t.rpm as f32,
            gear: t.gear,
            speed_kmh: (t.speed.abs() * 3.6) as f32,
            twist: t.frame_twist_deg as f32,
            lat_g: t.lat_g as f32,
            long_g: t.long_g as f32,
            fz: t.wheels.map(|w| w.fz as f32),
            sliding: t.wheels.map(|w| w.sliding as f32),
            thr: s.controls.throttle as f32,
            brk: s.controls.brake as f32,
            hb: s.controls.handbrake as f32,
            steer: s.controls.steer as f32,
            slide: rear_sliding(crate::ffb::rear_slip(t).0, speed_h),
            contact: s.stats.active > 0,
            scrape: t.underbody_force > SCRAPE_N,
            beta: {
                let vb = s.car.chassis_pose().rotation.inverse() * vel;
                crate::telemetry::body_slip_deg(vb.x, vb.z) as f32
            },
            yaw: t.yaw_rate.to_degrees() as f32,
        }
    }

    fn replay(v: &crate::rewind::View) -> Shown {
        use crate::rewind::ch;
        let c = &v.ch;
        Shown {
            rpm: c[ch::RPM],
            gear: c[ch::GEAR].round() as i32,
            speed_kmh: c[ch::SPEED].abs(),
            twist: c[ch::TWIST],
            lat_g: c[ch::LAT_G],
            long_g: c[ch::LONG_G],
            fz: std::array::from_fn(|i| c[ch::FZ + i]),
            sliding: std::array::from_fn(|i| c[ch::SLIDING + i]),
            thr: c[ch::THR],
            brk: c[ch::BRK],
            hb: c[ch::HB],
            steer: c[ch::STEER],
            slide: v.sliding,
            contact: c[ch::CONTACT] > 0.5,
            scrape: c[ch::UNDERBODY] as f64 > SCRAPE_N,
            beta: c[ch::BETA],
            yaw: c[ch::YAW],
        }
    }
}

/// "REPLAY  -12.3 s  0.5x", plus "paused" when not playing (ASCII: the HUD font has no
/// minus or times sign).
pub fn replay_tag(rel_s: f64, speed: f64, playing: bool) -> String {
    let t = format!("{:.1}", rel_s.abs());
    let sign = if rel_s < -0.05 { "-" } else { "" };
    let sp = if speed < 0.3 {
        "0.25"
    } else if speed < 0.6 {
        "0.5"
    } else {
        "1"
    };
    format!(
        "REPLAY  {sign}{t} s  {sp}x{}",
        if playing { "" } else { "  paused" }
    )
}

/// The input named on the status line. On the PC: `gather_input`'s own word for it
/// ("keyboard", "pad", "touch" or the wheel). On the touch layer (`touch`) the source the
/// player is using: a wheel by its name; touch while a finger drives or while the overlay
/// shows (`overlay`: it shows after a touch and hides on a key or a controller); otherwise
/// "controller" for a pad and "keyboard".
pub fn input_label(active: &str, touch: bool, overlay: bool) -> String {
    if !touch || active.starts_with("wheel") || active == "touch" {
        active.to_string()
    } else if overlay {
        "touch".to_string()
    } else if active == "pad" {
        "controller".to_string()
    } else {
        active.to_string()
    }
}

/// What the status line names, gathered from the car's descriptor, the sim and the input
/// (`status_line` words it). Every car alike: what a car shows comes from its descriptor
/// (its name, its engines, its options' roles, a transfer case).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The car's name (`CarDef::label`).
    pub car: &'static str,
    /// The engine fitted, and its key's hint where the car has more than one (" (E)").
    pub engine: String,
    pub engine_key: String,
    /// The car's options that matter while driving it (`Role::status_word`), in the
    /// descriptor's order: the word, the choice and a key's hint (the roof's).
    pub options: Vec<(&'static str, String, String)>,
    /// The 4x4 lever, engaged or not (None: no transfer case), and its key's hint.
    pub transfer: Option<bool>,
    pub transfer_key: String,
    /// The input in use (`input_label`) with the wheel's force feedback (" FFB on").
    pub input: String,
    /// The input aids (None: driving with a wheel, which has none).
    pub aids: Option<bool>,
    /// What is not at its default (`changed_items`; empty: everything is).
    pub changed: Vec<String>,
    pub paused: bool,
    pub contact: bool,
    pub scrape: bool,
    pub slide: bool,
    /// The touch layer: no keys to hint at, the help is the menu's.
    pub touch: bool,
}

/// The car's part of the status line, from its descriptor: its name, the engine (with
/// its key where it has more than one), the options that matter while driving it, the 4x4
/// lever; `key` gives an action's key hint (" (L)"). The rest is left empty.
pub fn car_status(s: &crate::sim::Sim, key: &dyn Fn(crate::keymap::Action) -> String, touch: bool) -> Status {
    use crate::cars::options;
    let options = s
        .kind
        .def()
        .options
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            let word = o.role.status_word()?;
            let choice = options::current(s, i)?;
            let name = options::choices(s, i).into_iter().nth(choice)?.0;
            // (The roof moves on the car's own control.)
            let k = if o.role == options::Role::Roof {
                key(crate::keymap::Action::CarControl)
            } else {
                String::new()
            };
            Some((word, name, k))
        })
        .collect();
    Status {
        car: s.kind.label(),
        engine: s.car.params().engine.name.to_string(),
        // (The engine key only where there is a swap.)
        engine_key: if s.kind.engine_swap() {
            key(crate::keymap::Action::Engine)
        } else {
            String::new()
        },
        options,
        transfer: s.kind.has_transfer().then(|| s.car.transfer_engaged()),
        transfer_key: key(crate::keymap::Action::CarControl),
        input: String::new(),
        aids: None,
        changed: vec![],
        paused: false,
        contact: false,
        scrape: false,
        slide: false,
        touch,
    }
}

/// The status line: the car and its engine, the options that matter for it, the input
/// and the aids, what is not at its default, the warnings, and the help key (on the PC).
pub fn status_line(s: &Status) -> String {
    let key = |h: &str| if s.touch { String::new() } else { h.to_string() };
    let mut p = vec![s.car.to_string(), format!("{}{}", s.engine, key(&s.engine_key))];
    for (word, choice, k) in &s.options {
        p.push(format!("{word} {choice}{}", key(k)));
    }
    if let Some(t) = s.transfer {
        p.push(format!("4x4 {}{}", if t { "in" } else { "out" }, key(&s.transfer_key)));
    }
    p.push(s.input.clone());
    if let Some(a) = s.aids {
        p.push(format!("aids {}", if a { "ON" } else { "OFF" }));
    }
    if !s.changed.is_empty() {
        p.push(format!("changed: {}", s.changed.join(", ")));
    }
    for (on, tag) in [
        (s.paused, "PAUSED"),
        (s.contact, "CONTACT"),
        (s.scrape, "SCRAPE"),
        (s.slide, "SLIDE"),
    ] {
        if on {
            p.push(tag.to_string());
        }
    }
    if !s.touch {
        p.push("H help".to_string());
    }
    p.join(" | ")
}

/// What is not at its default, for the status line's "changed:" item: the setup's values
/// changed from the car's defaults (as the drawer's "Changed from default" lists them),
/// and on the PC the frame-flex exaggeration and the body view (the touch layer has no
/// control for either).
pub fn changed_items(setup: usize, exaggeration: f64, body: crate::car_view::BodyMode, touch: bool) -> Vec<String> {
    let mut v = vec![];
    match setup {
        0 => {}
        1 => v.push("1 setup value".to_string()),
        n => v.push(format!("{n} setup values")),
    }
    if !touch {
        if exaggeration > 1.5 {
            v.push(format!("flex x{exaggeration:.0}"));
        }
        if body != crate::car_view::BodyMode::Solid {
            v.push(format!("body {}", body.label()));
        }
    }
    v
}

/// The setup's values changed from the car's defaults, counted again only when one of
/// them changes (the count asks for the car's factory parameters).
#[derive(Default)]
struct SetupChanged {
    kind: Option<crate::cars::CarKind>,
    values: Vec<f64>,
    count: usize,
}

impl SetupChanged {
    fn count(&mut self, kind: crate::cars::CarKind, p: &m7_physics::CarParams) -> usize {
        let values: Vec<f64> = crate::tuning::for_car(kind, p).map(|(_, t)| (t.get)(p)).collect();
        if self.kind != Some(kind) || self.values != values {
            let def = crate::control::defaults(kind, p);
            self.count = crate::tuning::for_car(kind, p)
                .filter(|(_, t)| crate::control::differs(t, p, def.of(t)))
                .count();
            self.kind = Some(kind);
            self.values = values;
        }
        self.count
    }
}

/// Where the world scene's bricks come from (`world_fetch::source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldSource {
    /// Over the network.
    Online,
    /// A folder on this computer.
    Folder,
    /// None set.
    None,
}

/// Where the scene being driven comes from, for the readout under the frame rate.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneFrom {
    /// A baked scene file: its format version and the release's scene pack it is (None:
    /// not the pack's file, a bake of one's own).
    File { format: u32, pack: Option<u32> },
    /// The world scene's bricks: their format's folder ("v10"), where they come from and
    /// whether a list of them was taken from the cache because the network did not answer.
    World {
        format: String,
        source: WorldSource,
        stale: bool,
    },
}

/// The scene readout's line: "tusa-cefalu | pack 5 | format v9", "tusa-cefalu | own bake
/// | format v10", "world | online | format v10".
pub fn scene_label(key: &str, from: &SceneFrom) -> String {
    match from {
        SceneFrom::File { format, pack } => format!(
            "{key} | {} | format v{format}",
            match pack {
                Some(n) => format!("pack {n}"),
                None => "own bake".to_string(),
            }
        ),
        SceneFrom::World { format, source, stale } => format!(
            "{key} | {} | format {format}",
            match (source, stale) {
                (WorldSource::Online, false) => "online",
                (WorldSource::Online, true) => "offline: cached copy",
                (WorldSource::Folder, _) => "from a folder",
                (WorldSource::None, _) => "no source",
            }
        ),
    }
}

/// The scene readout's line, worked out again only when the scene or its file changes or,
/// on the world scene, once a second (whether the network answered: `out_of_date` takes the
/// fetcher's lock, which a download holds while it trims the cache).
#[derive(Default)]
pub struct SceneLine {
    /// (the scene, its file's id, when it was asked)
    key: Option<(crate::scene::SceneId, crate::scene::FileId)>,
    asked: Option<bevy::platform::time::Instant>,
    source: Option<WorldSource>,
    line: Option<String>,
}

impl SceneLine {
    fn get(&mut self, s: &crate::sim::Sim) -> Option<&str> {
        use crate::scene::SceneId;
        let key = (s.scene, s.road.as_ref().map(|r| r.file).unwrap_or_default());
        let world = s.scene == SceneId::World;
        let stale = self.asked.is_none_or(|t| world && t.elapsed().as_secs_f32() >= 1.0);
        if self.key != Some(key) || stale {
            let from = match (s.scene, &s.road) {
                (SceneId::World, _) => Some(SceneFrom::World {
                    format: m7_scene::world::version_folder(),
                    source: *self.source.get_or_insert_with(world_source_now),
                    stale: crate::world_fetch::out_of_date(),
                }),
                (_, Some(r)) => {
                    let name = r.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    Some(SceneFrom::File {
                        format: r.file.format,
                        pack: crate::scene::release_pack(name, r.file.sum),
                    })
                }
                (_, None) => None,
            };
            self.line = from.map(|f| scene_label(&ascii(s.scene.key()), &f));
            self.key = Some(key);
            self.asked = Some(bevy::platform::time::Instant::now());
        }
        self.line.as_deref()
    }
}

/// Where the world's bricks come from this run (asked once: it reads the command line, the
/// environment and the disk).
fn world_source_now() -> WorldSource {
    match crate::world_fetch::source() {
        Some(crate::world_fetch::Source::Http(_)) => WorldSource::Online,
        Some(crate::world_fetch::Source::Folder(_)) => WorldSource::Folder,
        None => WorldSource::None,
    }
}

/// Write a HUD text only when it changes, so a text that holds still is not laid out
/// again.
fn put(t: &mut Mut<Text>, s: String) {
    if t.0 != s {
        t.0 = s;
    }
}

/// The REPLAY tag (and the replayed-input panel) shows while replaying, unless the pause
/// is only the touch help picture's, the touch menu's (`ui_pause_only`,
/// `touch_menu::ui_pause_only`) or the name prompt's (`NamePrompt::pause_is_ours`): no
/// replay was asked for.
pub fn replay_tag_shows(replaying: bool, ui_pause_only: bool) -> bool {
    replaying && !ui_pause_only
}

#[allow(clippy::type_complexity)]
fn update_hud(
    sim: Res<SimRes>,
    rate: Res<PhysRate>,
    flags: Res<UiFlags>,
    view: Res<ViewSettings>,
    wheel: Res<crate::wheel::WheelState>,
    rewind: Res<crate::telemetry::Rewind>,
    // (The touch layer's switches and its help picture's pause: not there in a bare test
    // app.)
    touch: Option<Res<crate::touch_view::TouchMode>>,
    touch_help: Option<Res<crate::touch_menu::TouchHelp>>,
    touch_menu: Option<Res<crate::touch_menu::TouchMenu>>,
    // ("Who's driving?" pauses too: no replay was asked for.)
    prompt: Option<Res<crate::name_prompt::NamePrompt>>,
    mut setup_changed: Local<SetupChanged>,
    mut scene_line: Local<SceneLine>,
    mut q_needle: Query<&mut UiTransform, (With<Needle>, Without<SpeedNeedle>)>,
    mut q_speed_needle: Query<&mut UiTransform, (With<SpeedNeedle>, Without<Needle>)>,
    mut q_text: ParamSet<(
        Query<&mut Text, With<GearText>>,
        Query<&mut Text, With<SpeedText>>,
        Query<&mut Text, With<RpmText>>,
        Query<&mut Text, With<TwistText>>,
        Query<&mut Text, With<FpsText>>,
        Query<&mut Text, With<StatusText>>,
        Query<&mut Text, Without<ReplayTag>>,
    )>,
    mut q_nodes: ParamSet<(
        Query<&mut Node, With<GgDot>>,
        Query<(&TyreBar, &mut Node, &mut BackgroundColor)>,
        Query<(&PedalBar, &mut Node)>,
        Query<&mut Node, With<SteerBar>>,
        Query<(&mut Node, &Children), With<ReplayTag>>,
    )>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    let on_touch = touch.as_ref().is_some_and(|t| t.enabled);
    let overlay = touch.as_ref().is_some_and(|t| t.visible);
    let s = &sim.0;
    let v = match rewind.shown() {
        Some(r) => Shown::replay(r),
        None => Shown::live(s),
    };
    let dials = s.kind.dials();
    for mut tr in &mut q_needle {
        tr.rotation = Rot2::degrees(rpm_angle(v.rpm, &dials));
    }
    for mut tr in &mut q_speed_needle {
        tr.rotation = Rot2::degrees(speed_angle(v.speed_kmh, &dials));
    }
    let gear = match v.gear {
        -1 => "R".to_string(),
        0 => "N".to_string(),
        g => g.to_string(),
    };
    for mut x in &mut q_text.p0() {
        put(&mut x, gear.clone());
    }
    for mut x in &mut q_text.p1() {
        put(&mut x, format!("{:.0}", v.speed_kmh));
    }
    for mut x in &mut q_text.p2() {
        put(&mut x, format!("{:>4.0} rpm", v.rpm));
    }
    for mut x in &mut q_text.p3() {
        put(&mut x, format!("frame twist {:+.3} deg", v.twist));
    }
    for mut x in &mut q_text.p4() {
        let mut fps = format!("{:.0} fps | physics {:.0} Hz", rate.fps, rate.hz);
        // Scenes from a file or the bricks: the scene and where it comes from; road scenes:
        // where the car is and what lies ahead (the HUD font has ASCII only).
        if let Some(l) = scene_line.get(s) {
            fps = format!("{fps}\n{l}");
        }
        if let Some(r) = s.route_readout() {
            // (Cut short with an ellipsis so it stays on one line in a narrow window.)
            let mut line = ascii(&r);
            if line.len() > 72 {
                line.truncate(69);
                line.push_str("...");
            }
            fps = format!("{fps}\n{line}");
        }
        put(&mut x, fps);
    }
    let key = |a| wheel.keys.hint(a);
    let with_wheel = wheel.active.starts_with("wheel");
    let status = Status {
        input: format!(
            "{}{}",
            input_label(&wheel.active, on_touch, overlay),
            wheel.ffb_label
        ),
        aids: (!with_wheel).then_some(s.shaper.traction_aid),
        changed: changed_items(
            setup_changed.count(s.kind, s.car.params()),
            view.exaggeration(),
            view.body_mode,
            on_touch,
        ),
        // Paused = replaying: the REPLAY tag says it.
        paused: flags.paused && !rewind.active,
        contact: v.contact,
        scrape: v.scrape,
        slide: v.slide,
        ..car_status(&s, &key, on_touch)
    };
    let line = status_line(&status);
    for mut x in &mut q_text.p5() {
        put(&mut x, line.clone());
    }
    for mut n in &mut q_nodes.p0() {
        let gx = (v.lat_g / 1.5).clamp(-1.0, 1.0);
        let gy = (v.long_g / 1.5).clamp(-1.0, 1.0);
        n.left = px(59.0 + gx * 65.0);
        n.top = px(59.0 - gy * 65.0);
    }
    for (b, mut n, mut c) in &mut q_nodes.p1() {
        n.height = percent((v.fz[b.0] / 4500.0 * 100.0).clamp(0.0, 100.0));
        c.0 = slip_colour(v.sliding[b.0]);
    }
    for (k, mut n) in &mut q_nodes.p2() {
        let x = match k {
            PedalBar::Throttle => v.thr,
            PedalBar::Brake => v.brk,
            PedalBar::Handbrake => v.hb,
        };
        n.height = percent(x * 100.0);
    }
    for mut n in &mut q_nodes.p3() {
        let st = v.steer;
        n.width = percent(st.abs() * 50.0);
        n.left = percent(if st < 0.0 { 50.0 + st * 50.0 } else { 50.0 });
    }
    let pause_only = crate::touch_menu::ui_pause_only(touch_help.as_deref(), touch_menu.as_deref())
        || prompt.is_some_and(|p| p.pause_is_ours());
    let tag = replay_tag_shows(rewind.active, pause_only).then(|| {
        replay_tag(
            rewind.cursor_rel(),
            rewind.head.speed(),
            rewind.head.playing,
        )
    });
    let mut tag_child = None;
    for (mut n, children) in &mut q_nodes.p4() {
        n.display = if tag.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        tag_child = children.first().copied();
    }
    if let (Some(tag), Some(c)) = (tag, tag_child) {
        if let Ok(mut x) = q_text.p6().get_mut(c) {
            if x.0 != tag {
                x.0 = tag;
            }
        }
    }
}

/// A gear's name on the HUD.
fn gear_name(g: i32) -> String {
    match g {
        -1 => "R".to_string(),
        0 => "N".to_string(),
        g => g.to_string(),
    }
}

/// What a gearbox without synchromesh is doing, for the HUD (None: in gear, nothing to
/// say; always None for a gearbox with synchromesh). A change in progress with its stage
/// and the time it has taken; the lever held in neutral, with the speed the gearbox input
/// turns at and the speeds the gears either side need (what a driver matching the revs
/// himself goes by); gears grinding.
pub fn shift_note(car: &m7_physics::Car) -> Option<String> {
    use m7_physics::driveline::{DogStage, ShiftPhase};
    let p = car.params();
    p.driveline.crash_box.as_ref()?;
    let gb = car.gearbox();
    let t = car.telemetry();
    let grind = if gb.grind_rate > 0.0 { "  GRINDING" } else { "" };
    // The speed a gear's input needs at this road speed [rpm] (the driven wheels').
    let wheels = 0.5 * (t.wheels[2].spin_speed + t.wheels[3].spin_speed);
    let needs = |g: i32| {
        p.driveline
            .overall_ratio(g)
            .map(|r| (wheels * r).abs() * 60.0 / std::f64::consts::TAU)
    };
    match gb.phase {
        ShiftPhase::Dog { stage, total, up, from, assist, .. } => {
            let what = match (stage, assist, up) {
                (DogStage::Declutch, ..) => "clutch in",
                (DogStage::Match, _, true) => "clutch out in neutral, revs falling",
                (DogStage::Match, _, false) => "clutch out in neutral, blip",
                (DogStage::Release, ..) => "clutch in again",
                (DogStage::Wait, ..) => "waiting for the speeds to meet",
                (DogStage::Push, true, _) => "into gear",
                (DogStage::Push, false, _) => "pushing the lever",
            };
            Some(format!(
                "SHIFT {} > {}: {what}  {total:.1} s{grind}",
                gear_name(from),
                gear_name(gb.target)
            ))
        }
        ShiftPhase::NeutralHeld { from } => {
            let mut s = format!("NEUTRAL  gearbox input {:.0} rpm", t.gearbox_input_rpm.abs());
            for g in [from + 1, from - 1] {
                if let (true, Some(n)) = (g >= 1, needs(g)) {
                    s += &format!("  |  {} needs {n:.0}", gear_name(g));
                }
            }
            Some(s + grind)
        }
        _ if gb.grind_rate > 0.0 => Some("GRINDING".to_string()),
        _ => None,
    }
}

/// A refused change in words (`Telemetry::shift_refusal`).
pub fn refusal_note(code: i32) -> Option<&'static str> {
    match code {
        1 => Some("SHIFT REFUSED: that gear would over-rev the engine at this speed"),
        2 => Some("SHIFT REFUSED: the car is rolling the other way"),
        3 => Some("SHIFT GIVEN UP: the speeds did not meet - neutral, try again"),
        _ => None,
    }
}

/// How long a refused change stays on the HUD [s].
const REFUSAL_SHOWN: f64 = 2.5;

/// The last refusal shown: the count of refusals it was the latest of and until when (app
/// time) it stays up.
#[derive(Default)]
struct RefusalShown {
    seen: Option<(u32, i32)>,
    until: f64,
}

impl RefusalShown {
    /// The refusal to show at `now` given the gearbox's count of refused changes and its
    /// last refusal: a new one for `REFUSAL_SHOWN` seconds.
    fn update(&mut self, now: f64, refusals: u32, code: i32) -> Option<&'static str> {
        let key = (refusals, code);
        if self.seen != Some(key) {
            // (Nothing at the start, on another car or after a reset: only a refusal
            // that happens while watching.)
            let fresh = self.seen.is_some_and(|(n, c)| refusals > n || (code != 0 && code != c));
            self.seen = Some(key);
            self.until = if fresh && code != 0 { now + REFUSAL_SHOWN } else { 0.0 };
        }
        if now < self.until {
            refusal_note(code)
        } else {
            None
        }
    }
}

/// The g-g diagram's numbers ("lat +0.82  long -0.40 g").
pub fn gg_text(lat_g: f32, long_g: f32) -> String {
    format!(
        "lat {:+.2}  long {:+.2} g",
        unsigned_zero(lat_g, 100.0),
        unsigned_zero(long_g, 100.0)
    )
}

/// `x` rounded to 1/`per`, with no minus on a zero (adding +0 turns -0 into +0).
fn unsigned_zero(x: f32, per: f32) -> f32 {
    (x * per).round() / per + 0.0
}

/// The body slip angle and the yaw rate under the tyres ("drift +12 deg  yaw -35 deg/s").
pub fn drift_text(beta_deg: f32, yaw_deg_s: f32) -> String {
    format!(
        // (padded to a fixed width, so the panel keeps its size as the figures change)
        "drift {:+4.0} deg  yaw {:+4.0} deg/s",
        unsigned_zero(beta_deg, 1.0),
        unsigned_zero(yaw_deg_s, 1.0)
    )
}

/// The word under a tyre's bar: the ground under it, "air" off the ground.
pub fn ground_word(feel: crate::feel::Feel, load_n: f32) -> &'static str {
    if load_n > 0.0 {
        feel.word()
    } else {
        "air"
    }
}

/// The bottom right panel's words: the g-g numbers, the ground under each tyre, the body
/// slip and the yaw rate (live, or the replayed frame while paused).
fn update_panel(
    sim: Res<SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q_gg: Query<&mut Text, (With<GgText>, Without<GroundText>, Without<DriftText>)>,
    mut q_ground: Query<(&GroundText, &mut Text), (Without<GgText>, Without<DriftText>)>,
    mut q_drift: Query<&mut Text, (With<DriftText>, Without<GgText>, Without<GroundText>)>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    let s = &sim.0;
    let (v, replay) = match rewind.shown() {
        Some(r) => (Shown::replay(r), Some(r)),
        None => (Shown::live(s), None),
    };
    for mut x in &mut q_gg {
        put(&mut x, gg_text(v.lat_g, v.long_g));
    }
    for mut x in &mut q_drift {
        put(&mut x, drift_text(v.beta, v.yaw));
    }
    if q_ground.is_empty() {
        return;
    }
    let p = s.car.params();
    let t = s.car.telemetry();
    for (g, mut x) in &mut q_ground {
        let i = g.0;
        let [cx, cy, cz] = match replay {
            Some(r) => r.wheel_contact(
                i,
                if i < 2 {
                    p.tyre_front.radius
                } else {
                    p.tyre_rear.radius
                },
            ),
            None => {
                let c = t.wheels[i].contact;
                [c.x, c.y, c.z]
            }
        };
        let word = ground_word(crate::feel::at(s, cx, cz, cy), v.fz[i]);
        if x.0 != word {
            x.0 = word.to_string();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_control_hud(
    ui: Res<crate::control::ControlUi>,
    sim: Res<SimRes>,
    time: Res<Time>,
    rewind: Res<crate::telemetry::Rewind>,
    mut refusal: Local<RefusalShown>,
    mut held_since: Local<Option<f64>>,
    wheel: Res<crate::wheel::WheelState>,
    mut q_toast: Query<(&mut Node, &Children), (With<ToastText>, Without<McpText>)>,
    mut q_mcp: Query<(&mut Node, &Children), (With<McpText>, Without<ToastText>)>,
    mut q_text: Query<&mut Text>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    for (mut node, children) in &mut q_toast {
        // A physics fault stays on screen until the car is reset.
        // (With the reset key bound now.)
        let fault =
            sim.0
                .fault_message()
                .map(|f| match wheel.keys.first(crate::keymap::Action::Reset) {
                    Some(k) => format!("{f} - press {k} to reset"),
                    None => format!("{f} - reset the car (gamepad Back)"),
                });
        // A gearbox without synchromesh: the change in progress, a refused one for a
        // moment (live only: neither is recorded).
        let gb = sim.0.car.gearbox();
        let refused = refusal.update(
            time.elapsed_secs_f64(),
            gb.refusals,
            sim.0.car.telemetry().shift_refusal,
        );
        let live = rewind.shown().is_none();
        let shift = if live { shift_note(&sim.0.car) } else { None };
        let refused = if live { refused } else { None };
        // The world scene holding for its ground: why, when an object could not be read; a
        // wait of more than a second, said too.
        let now = time.elapsed_secs_f64();
        *held_since = sim.0.world_hold.then(|| held_since.unwrap_or(now));
        let held = sim
            .0
            .world_note
            .clone()
            .filter(|_| sim.0.world_hold)
            .or_else(|| {
                held_since
                    .filter(|t| now - t > 1.0)
                    .map(|_| "reading the ground round the car...".to_string())
            })
            .or_else(|| {
                // (a place asked for that has no ground, for a few seconds)
                sim.0
                    .world_said
                    .as_ref()
                    .filter(|(_, t)| t.elapsed().as_secs_f64() < 8.0)
                    .map(|(m, _)| m.clone())
            });
        node.display = if ui.toasts.is_empty()
            && fault.is_none()
            && shift.is_none()
            && refused.is_none()
            && held.is_none()
        {
            Display::None
        } else {
            Display::Flex
        };
        let msg = fault
            .as_deref()
            .into_iter()
            .chain(held.as_deref())
            .chain(refused)
            .chain(shift.as_deref())
            .chain(ui.toasts.iter().map(|(m, _)| m.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        for c in children.iter() {
            if let Ok(mut t) = q_text.get_mut(c) {
                if t.0 != msg {
                    t.0 = msg.clone();
                }
            }
        }
    }
    // The badge names who is connected: an MCP client, a tuning page, or both.
    let badge = match (ui.clients > 0, ui.web_clients > 0) {
        (true, true) => "MCP + WEB",
        (true, false) => "MCP",
        (false, true) => "WEB",
        (false, false) => "",
    };
    for (mut node, children) in &mut q_mcp {
        node.display = if badge.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        for c in children.iter() {
            if let Ok(mut t) = q_text.get_mut(c) {
                if !badge.is_empty() && t.0 != badge {
                    t.0 = badge.to_string();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_tag() {
        let d = |x: f32| x.to_radians();
        assert!(rear_sliding(d(8.0), 10.0));
        assert!(rear_sliding(d(-8.0), 10.0));
        assert!(!rear_sliding(d(6.0), 10.0));
        assert!(!rear_sliding(d(30.0), 4.0), "below 15 km/h");
        assert!(!rear_sliding(f32::NAN, 10.0));
    }

    /// The city car's gearbox on the HUD: nothing in gear; an assisted change shown from
    /// the lever to the dogs home, stage by stage, with the time; a change that would
    /// over-rev refused, the refusal up for a moment and then gone; by hand, the lever in
    /// neutral with the speeds to match. Never anything on a car with synchromesh.
    #[test]
    fn gearbox_without_synchromesh_shown() {
        use crate::cars::CarKind;
        use crate::shaping::RawInput;
        use m7_physics::driveline::ShiftPhase;
        let mut sim = crate::sim::Sim::new();
        let go = RawInput {
            throttle: 1.0,
            direct_pedals: true,
            direct_steer: true,
            ..Default::default()
        };
        // (The roadster changing gear: no note.)
        for k in 0..3000 {
            if k == 2000 {
                sim.queue_shift(true);
            }
            sim.tick(&go);
            assert_eq!(shift_note(&sim.car), None);
        }
        sim.set_car(CarKind::CityCar);
        while sim.car.telemetry().rpm < 4000.0 {
            sim.tick(&go);
            assert_eq!(shift_note(&sim.car), None, "in gear: nothing to say");
        }
        sim.queue_shift(true);
        let mut notes: Vec<String> = Vec::new();
        let mut ticks = 0;
        loop {
            sim.tick(&go);
            ticks += 1;
            match (sim.car.gearbox().phase, shift_note(&sim.car)) {
                (ShiftPhase::Dog { .. }, Some(n)) => {
                    assert!(n.starts_with("SHIFT 1 > 2: "), "{n}");
                    let stage = n.split("  ").next().unwrap().to_string();
                    if notes.last() != Some(&stage) {
                        notes.push(stage);
                    }
                }
                (ShiftPhase::Dog { .. }, None) => panic!("a change in progress not shown"),
                _ if sim.car.gearbox().gear == 2 => break,
                _ => {}
            }
            assert!(ticks < 6000, "the change did not finish");
        }
        let secs = ticks as f64 * crate::sim::DT;
        assert!((1.0..2.5).contains(&secs), "an assisted change up took {secs:.2} s");
        assert!(notes.len() >= 4, "stages shown: {notes:?}");
        assert!(notes[0].ends_with("clutch in") && notes[1].ends_with("revs falling"), "{notes:?}");
        // A second press while it works is ignored (the lever is busy).
        while sim.car.telemetry().rpm < 3700.0 {
            sim.tick(&go);
        }
        // Down to first at this speed would over-rev: refused, shown, then gone.
        let mut shown = RefusalShown::default();
        let code = |s: &crate::sim::Sim| s.car.telemetry().shift_refusal;
        assert_eq!(shown.update(0.0, sim.car.gearbox().refusals, code(&sim)), None);
        sim.queue_shift(false);
        for _ in 0..200 {
            sim.tick(&go);
        }
        assert_eq!((sim.car.gearbox().gear, code(&sim)), (2, 1));
        let note = shown.update(10.0, sim.car.gearbox().refusals, code(&sim));
        assert_eq!(note, refusal_note(1));
        assert!(note.unwrap().contains("over-rev"));
        assert_eq!(shown.update(10.0 + REFUSAL_SHOWN - 0.1, sim.car.gearbox().refusals, code(&sim)), note);
        assert_eq!(shown.update(10.0 + REFUSAL_SHOWN + 0.1, sim.car.gearbox().refusals, code(&sim)), None);
        // (A refusal already there when the HUD first looks is not news.)
        assert_eq!(RefusalShown::default().update(0.0, sim.car.gearbox().refusals, code(&sim)), None);
        assert!(refusal_note(2).unwrap().contains("other way") && refusal_note(0).is_none());
        // By hand: a press takes the lever out of gear; the speeds are not matched, so
        // it comes to rest in neutral, and the HUD says what the gears either side need.
        sim.set_shift_assist(false);
        sim.queue_shift(true);
        let mut pushed = false;
        for _ in 0..1500 {
            sim.tick(&go);
            if let Some(n) = shift_note(&sim.car) {
                pushed |= n.contains("pushing the lever");
            }
        }
        assert!(pushed, "the push was not shown");
        let n = shift_note(&sim.car).expect("held in neutral");
        assert!(n.starts_with("NEUTRAL  gearbox input ") && n.contains("3 needs ") && n.contains("1 needs "), "{n}");
        assert!(matches!(sim.car.gearbox().phase, ShiftPhase::NeutralHeld { from: 2 }));
        // As a keyboard or pad player does it (no clutch pedal: the clutch stays in while
        // the lever is in neutral): off the throttle until the gearbox input has fallen to
        // what third needs, then the lever again, and it goes in without a refusal.
        let lift = RawInput { throttle: 0.0, ..go };
        let needs = |sim: &crate::sim::Sim| {
            let t = sim.car.telemetry();
            0.5 * (t.wheels[2].spin_speed + t.wheels[3].spin_speed) * sim.car.params().driveline.overall_ratio(3).unwrap() * 60.0 / std::f64::consts::TAU
        };
        let mut waited = 0;
        while sim.car.telemetry().gearbox_input_rpm > needs(&sim) + 40.0 {
            sim.tick(&lift);
            waited += 1;
            assert!(waited < 8000, "the input never fell to third's speed ({:.0} rpm, needs {:.0})", sim.car.telemetry().gearbox_input_rpm, needs(&sim));
        }
        sim.queue_shift(true);
        for _ in 0..1500 {
            sim.tick(&lift);
        }
        assert_eq!(sim.car.gearbox().gear, 3, "by hand, revs matched: {:?}", sim.car.gearbox().phase);
        assert_eq!(shift_note(&sim.car), None);
    }

    #[test]
    fn replay_tag_text() {
        assert_eq!(replay_tag(-12.34, 0.5, true), "REPLAY  -12.3 s  0.5x");
        assert_eq!(replay_tag(0.0, 1.0, false), "REPLAY  0.0 s  1x  paused");
        assert_eq!(replay_tag(-2.0, 0.25, true), "REPLAY  -2.0 s  0.25x");
    }

    #[test]
    fn status_line_input_on_the_pc_is_the_device() {
        for a in ["keyboard", "pad", "touch", "wheel (G29)"] {
            for overlay in [false, true] {
                assert_eq!(input_label(a, false, overlay), a);
            }
        }
    }

    #[test]
    fn status_line_input_on_the_touch_layer_names_the_source() {
        // (gather_input's word, the overlay shows) -> label
        assert_eq!(input_label("touch", true, true), "touch");
        assert_eq!(input_label("touch", true, false), "touch");
        assert_eq!(input_label("keyboard", true, true), "touch", "nothing attached");
        assert_eq!(input_label("pad", true, true), "touch", "a finger came last");
        assert_eq!(input_label("pad", true, false), "controller");
        assert_eq!(input_label("keyboard", true, false), "keyboard");
        assert_eq!(input_label("wheel (G29)", true, true), "wheel (G29)");
    }

    /// The status line of car `kind` as it starts, on the PC with the default keys and the
    /// keyboard, aids on, nothing changed (`touch`: on the touch layer).
    fn usual(kind: crate::cars::CarKind, touch: bool) -> String {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(kind);
        let keys = crate::keymap::KeyMap::default();
        let key = |a| keys.hint(a);
        status_line(&Status {
            input: if touch { "touch" } else { "keyboard" }.into(),
            aids: Some(true),
            ..car_status(&sim, &key, touch)
        })
    }

    #[test]
    fn status_line_of_every_car_names_it_and_its_engine() {
        for k in crate::cars::CarKind::ALL {
            let sim = {
                let mut s = crate::sim::Sim::new();
                s.set_car(k);
                s
            };
            let line = usual(k, false);
            let parts: Vec<&str> = line.split(" | ").collect();
            assert_eq!(parts[0], k.label(), "{line}");
            assert!(parts[1].starts_with(sim.car.params().engine.name), "{line}");
            assert_eq!(k.engine_swap(), parts[1].ends_with(')'), "engine key only with a swap: {line}");
            assert_eq!(k.has_transfer(), line.contains("| 4x4 "), "{line}");
            assert!(line.ends_with("| keyboard | aids ON | H help"), "{line}");
            for o in k.def().options {
                if let Some(w) = o.role.status_word() {
                    assert!(line.contains(&format!("| {w} ")), "{w} missing: {line}");
                }
            }
            assert!(!line.contains("cam") && !line.contains("flex") && !line.contains("body"), "{line}");
            assert!(line.is_ascii(), "{line}");
        }
    }

    #[test]
    fn status_line_on_the_touch_layer_has_no_keys() {
        for k in crate::cars::CarKind::ALL {
            let line = usual(k, true);
            assert!(!line.contains('('), "no key hints: {line}");
            assert!(!line.contains("H help"), "{line}");
            assert!(line.ends_with("| touch | aids ON"), "{line}");
        }
    }

    #[test]
    fn status_line_items_per_state() {
        let base = Status {
            car: "roadster",
            engine: "1.6 sixteen-valve".into(),
            engine_key: String::new(),
            options: vec![],
            transfer: None,
            transfer_key: " (X)".into(),
            input: "keyboard".into(),
            aids: Some(true),
            changed: vec![],
            paused: false,
            contact: false,
            scrape: false,
            slide: false,
            touch: false,
        };
        assert_eq!(status_line(&base), "roadster | 1.6 sixteen-valve | keyboard | aids ON | H help");
        let off = Status { aids: Some(false), ..base.clone() };
        assert!(status_line(&off).contains("| aids OFF |"));
        // A wheel has no aids: the item is left out.
        let wheel = Status { input: "wheel (G29) FFB on".into(), aids: None, ..base.clone() };
        assert_eq!(status_line(&wheel), "roadster | 1.6 sixteen-valve | wheel (G29) FFB on | H help");
        let four = Status { transfer: Some(true), ..base.clone() };
        assert!(status_line(&four).contains("| 4x4 in (X) |"));
        let four = Status { transfer: Some(false), touch: true, ..base.clone() };
        assert!(status_line(&four).contains("| 4x4 out |"));
        let opts = Status {
            options: vec![("tyres", "slick".into(), String::new()), ("roof", "open".into(), " (X)".into())],
            ..base.clone()
        };
        assert!(status_line(&opts).contains("| tyres slick | roof open (X) |"));
        let changed = Status { changed: vec!["3 setup values".into(), "flex x20".into()], ..base.clone() };
        assert!(status_line(&changed).contains("| changed: 3 setup values, flex x20 |"));
        // The warnings in a fixed order, before the help key.
        let all = Status { paused: true, contact: true, scrape: true, slide: true, ..base.clone() };
        assert!(status_line(&all).ends_with("| PAUSED | CONTACT | SCRAPE | SLIDE | H help"));
    }

    #[test]
    fn changed_items_name_what_is_not_default() {
        use crate::car_view::BodyMode;
        let solid = BodyMode::default();
        let one = crate::car_view::ViewSettings::default().exaggeration();
        assert!(changed_items(0, one, solid, false).is_empty());
        assert_eq!(changed_items(1, one, solid, false), ["1 setup value"]);
        assert_eq!(changed_items(4, one, solid, false), ["4 setup values"]);
        let flex = changed_items(0, 20.0, solid, false);
        assert_eq!(flex, ["flex x20"]);
        // The touch layer has no control for the twist view or the body.
        assert!(changed_items(0, 20.0, solid, true).is_empty());
    }

    #[test]
    fn panel_texts() {
        assert_eq!(gg_text(0.213, -0.05), "lat +0.21  long -0.05 g");
        assert_eq!(gg_text(-0.001, 0.004), "lat +0.00  long +0.00 g", "no minus on zero");
        assert_eq!(drift_text(-0.4, 9.2), "drift   +0 deg  yaw   +9 deg/s", "no minus on zero");
        assert_eq!(drift_text(-12.6, -30.0), "drift  -13 deg  yaw  -30 deg/s");
        assert_eq!(drift_text(0.0, 0.0).len(), drift_text(-180.0, -250.0).len(), "one width");
        assert_eq!(ground_word(crate::feel::Feel::Gravel, 2500.0), "gravel");
        assert_eq!(ground_word(crate::feel::Feel::Rubber, 0.0), "air");
    }

    #[test]
    fn scene_labels() {
        let pack = SceneFrom::File { format: 9, pack: Some(5) };
        assert_eq!(scene_label("tusa-cefalu", &pack), "tusa-cefalu | pack 5 | format v9");
        let own = SceneFrom::File { format: 10, pack: None };
        assert_eq!(scene_label("busa", &own), "busa | own bake | format v10");
        let w = |source, stale| SceneFrom::World { format: "v10".into(), source, stale };
        assert_eq!(scene_label("world", &w(WorldSource::Online, false)), "world | online | format v10");
        assert_eq!(scene_label("world", &w(WorldSource::Online, true)), "world | offline: cached copy | format v10");
        assert_eq!(scene_label("world", &w(WorldSource::Folder, false)), "world | from a folder | format v10");
    }

    /// Lines of `text` word-wrapped greedily at `chars` characters (as the HUD's text wraps
    /// at the window's edge).
    fn wrapped_lines(text: &str, chars: usize) -> usize {
        let (mut lines, mut len) = (1, 0);
        for w in text.split(' ') {
            let add = if len == 0 { w.len() } else { len + 1 + w.len() };
            if add > chars && len > 0 {
                lines += 1;
                len = w.len();
            } else {
                len = add;
            }
        }
        lines
    }

    /// Characters across a window `w` px wide: the line's 12 px margins, FiraMono at 14 px
    /// (8.4 px a character, measured from a picture).
    fn across(w: f32) -> usize {
        ((w - 24.0) / 8.4) as usize
    }

    #[test]
    fn status_line_fits_one_line_at_1280_for_every_car() {
        for k in crate::cars::CarKind::ALL {
            let line = usual(k, false);
            assert_eq!(wrapped_lines(&line, across(1280.0)), 1, "{} chars: {line}", line.len());
        }
    }

    #[test]
    fn the_busiest_status_line_wraps_to_few_lines() {
        // Every item at once, the longest car's options, a wheel's name and all warnings.
        for k in crate::cars::CarKind::ALL {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(k);
            let keys = crate::keymap::KeyMap::default();
            let key = |a| keys.hint(a);
            let line = status_line(&Status {
                input: "wheel (Logitech G923 Racing Wheel) FFB on".into(),
                aids: Some(false),
                changed: vec!["12 setup values".into(), "flex x20".into(), "body translucent".into()],
                paused: true,
                contact: true,
                scrape: true,
                slide: true,
                ..car_status(&sim, &key, false)
            });
            assert!(wrapped_lines(&line, across(1280.0)) <= 2, "{line}");
            assert!(wrapped_lines(&line, across(800.0)) <= 3, "{line}");
        }
    }

    #[test]
    fn scene_pack_found_by_the_files_checksum() {
        let list = "base = https://example.org/releases/download/scenes-6\n\
                    fnv1a 5 c52ea8c701ad0ee9  busa.m7scene\n\
                    fnv1a 6 00000000000000aa  busa.m7scene\n";
        assert_eq!(crate::scene::pack_of(list, "busa.m7scene", 0xc52e_a8c7_01ad_0ee9), Some(5), "an older pack's file");
        assert_eq!(crate::scene::pack_of(list, "busa.m7scene", 0xaa), Some(6));
        assert_eq!(crate::scene::pack_of(list, "busa.m7scene", 1), None, "own bake");
        assert_eq!(crate::scene::pack_of(list, "tusa-cefalu.m7scene", 0xc52e_a8c7_01ad_0ee9), None);
        // The list compiled in names every scene file it pins, with the pack it pins: a
        // rebake that forgets the new lines fails here.
        let now = crate::scene::pinned_pack(crate::scene::PACK_LIST).expect("a scenes-N base");
        let pinned: Vec<&str> = crate::scene::PACK_LIST
            .lines()
            .filter(|l| l.len() > 66 && l.as_bytes()[64] == b' ' && l.ends_with(".m7scene"))
            .map(|l| l[66..].trim())
            .collect();
        assert!(!pinned.is_empty());
        for f in pinned {
            assert!(
                crate::scene::fnv_lines(crate::scene::PACK_LIST).any(|(n, _, g)| n == now && g == f),
                "packaging/scenes.txt pins {f} of pack {now} but has no fnv1a {now} line for it"
            );
        }
    }

    #[test]
    fn scene_file_id_from_bytes() {
        let mut b = b"M7SCENE\0".to_vec();
        b.extend_from_slice(&9u32.to_le_bytes());
        b.extend_from_slice(&[0; 20]);
        b.extend_from_slice(&0x0102_0304_0506_0708u64.to_le_bytes());
        let id = crate::scene::FileId::of_bytes(&b);
        assert_eq!((id.format, id.sum), (9, 0x0102_0304_0506_0708));
        assert_eq!(crate::scene::FileId::of_bytes(b"short"), Default::default());
    }

    #[test]
    fn replay_tag_hidden_under_the_help_pause_only() {
        assert!(replay_tag_shows(true, false));
        assert!(
            !replay_tag_shows(true, true),
            "the help or menu paused, no replay asked for"
        );
        assert!(!replay_tag_shows(false, false));
    }
}

/// Latin letters without their accents (the HUD font is ASCII only); other characters
/// become '-'.
pub(crate) fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'á' | 'â' => 'a',
            'è' | 'é' | 'ê' => 'e',
            'ì' | 'í' | 'î' => 'i',
            'ò' | 'ó' | 'ô' => 'o',
            'ù' | 'ú' | 'û' => 'u',
            'À' | 'Á' => 'A',
            'È' | 'É' => 'E',
            'Ì' | 'Í' => 'I',
            'Ò' | 'Ó' => 'O',
            'Ù' | 'Ú' => 'U',
            c if c.is_ascii() => c,
            _ => '-',
        })
        .collect()
}
