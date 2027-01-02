use super::*;
use crate::controls::shaping::RawInput;
use crate::sim::Sim;

fn full() -> RawInput {
    RawInput { throttle: 1.0, ..RawInput::default() }
}

fn run(sim: &mut Sim, s: f64, raw: &RawInput) {
    for _ in 0..(s / DT).round() as u64 {
        sim.tick(raw);
    }
}

fn at(sim: &Sim) -> [f64; 3] {
    sim.cars[0].car.chassis_pose().translation.vector.into()
}

/// A held car stands where it was put down, whatever is pressed, while the simulation's time goes on; the card counts
/// 3, 2, 1 in whole seconds; then the car drives off.
#[test]
fn a_held_car_stands_for_its_time_and_then_goes() {
    let mut sim = Sim::new();
    sim.teleport(0, [0.0, 0.0], 0.0);
    sim.hold(0, RESET);
    let (start, here) = (sim.ticks, at(&sim));
    let count = |sim: &Sim| sim.held(0).map(|h| h.count(sim.ticks));
    assert_eq!(count(&sim), Some(3));
    run(&mut sim, 0.999, &full());
    assert_eq!(count(&sim), Some(3));
    run(&mut sim, 0.001, &full());
    assert_eq!(count(&sim), Some(2));
    sim.cars[0].queue_shift(true);
    run(&mut sim, 1.999, &full());
    assert_eq!((count(&sim), at(&sim)), (Some(1), here));
    assert_eq!(sim.cars[0].steer_torque, 0.0);
    run(&mut sim, 0.001, &full());
    assert_eq!((count(&sim), at(&sim), sim.ticks - start), (None, here, 3000));
    let gear = sim.cars[0].car.telemetry().gear;
    run(&mut sim, 0.05, &RawInput::default());
    assert_eq!(sim.cars[0].car.telemetry().gear, gear, "the shift pressed meanwhile is lost");
    run(&mut sim, 3.0, &full());
    let gone = (at(&sim)[0] - here[0]).hypot(at(&sim)[2] - here[2]);
    assert!(gone > 2.0, "{gone:.2} m");
}

/// The reset key does nothing while the car is held: the wait is not begun again, and no reset is counted.
#[test]
fn the_reset_key_does_nothing_in_a_hold() {
    let mut sim = Sim::new();
    sim.reset_in_place(0);
    sim.hold(0, RESET);
    run(&mut sim, 1.0, &full());
    let before = (sim.cars[0].resets, sim.cars[0].resets_in_place, *sim.held(0).unwrap());
    sim.reset_in_place(0);
    assert_eq!((sim.cars[0].resets, sim.cars[0].resets_in_place, *sim.held(0).unwrap()), before);
    run(&mut sim, 2.0, &full());
    sim.reset_in_place(0);
    assert_eq!(sim.cars[0].resets, before.0.wrapping_add(1), "and works again after it");
}

/// Put down anywhere else, by the restart key, back at the start or as another car, it is held no longer. A replay
/// knows when it was off the road.
#[test]
fn a_car_moved_elsewhere_is_held_no_longer() {
    let moves: [fn(&mut Sim); 3] = [|s| s.teleport(0, [5.0, 5.0], 0.0), |s| s.reset_to_start(0), |s| s.set_car(0, crate::cars::CarKind::Piera)];
    for (k, go) in moves.into_iter().enumerate() {
        let mut sim = Sim::new();
        run(&mut sim, 0.5, &full());
        sim.hold(0, RESET);
        run(&mut sim, 1.0, &full());
        go(&mut sim);
        assert!(sim.held(0).is_none(), "move {k}");
        let t = sim.ticks as f64 * DT;
        run(&mut sim, 0.5, &full());
        assert!(!sim.held_at(0, t - 1.2) && sim.held_at(0, t - 0.5) && !sim.held_at(0, t + 0.1), "move {k}");
    }
}

/// P in the wait: the count and the clock stand as long as the game is paused, and go on from there. The reset key
/// pressed meanwhile does nothing either.
#[test]
fn a_pause_holds_the_count() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{Time, World};
    let mut sim = Sim::new();
    sim.reset_in_place(0);
    sim.hold(0, RESET);
    run(&mut sim, 1.5, &full());
    let (ticks, resets) = (sim.ticks, sim.cars[0].resets);
    let mut w = World::new();
    w.insert_resource(crate::SimRes(sim));
    w.insert_resource(crate::UiFlags { help: false, paused: true, autodrive: false, frozen: false, waiting: false });
    w.init_resource::<Time>();
    w.init_resource::<crate::controls::Seat>();
    w.init_resource::<crate::replay::Rewind>();
    w.init_resource::<crate::PhysRate>();
    w.init_resource::<crate::recorder::Recorder>();
    for _ in 0..120 {
        w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));
        w.resource_mut::<crate::SimRes>().0.reset_in_place(0);
        w.run_system_once(crate::step_physics).unwrap();
    }
    let sim = &mut w.resource_mut::<crate::SimRes>().0;
    let count = |sim: &Sim| sim.held(0).map(|h| h.count(sim.ticks));
    assert_eq!((sim.ticks, sim.cars[0].resets, count(sim)), (ticks, resets, Some(2)));
    run(sim, 1.499, &full());
    assert_eq!(count(sim), Some(1));
    run(sim, 0.001, &full());
    assert_eq!(count(sim), None);
}

/// Each car is held by itself: one waits while the other drives as it does alone, to the bit; two waits that overlap
/// end each at its own time; and the second car drives off after its own.
#[test]
fn one_car_is_held_while_the_other_drives() {
    use crate::controls::settings::Settings;
    let two = || {
        let mut sim = Sim::new();
        let second = crate::sim_car::SimCar::new(sim.cars[0].kind, sim.terrain.clone(), Settings::fixture());
        sim.cars.push(second);
        let (p, yaw) = sim.layout.spawn;
        sim.teleport(0, p, yaw);
        sim.teleport(1, [p[0], p[1] + 6.0], yaw);
        sim
    };
    let place = |sim: &Sim, i: usize| sim.cars[i].car.chassis_pose();
    for (held, other) in [(0, 1), (1, 0)] {
        let (mut sim, mut free) = (two(), two());
        sim.hold(held, RESET);
        let here = place(&sim, held);
        run(&mut sim, 2.0, &full());
        run(&mut free, 2.0, &full());
        assert_eq!((place(&sim, held), place(&sim, other)), (here, place(&free, other)), "car {held} held");
        assert!((place(&sim, other).translation.vector - place(&two(), other).translation.vector).norm() > 1.0);
        // (The second wait begins 2 s into the first.)
        sim.hold(other, RESET);
        let there = place(&sim, other);
        run(&mut sim, 1.0, &full());
        assert!(sim.held(held).is_none() && sim.held(other).is_some());
        run(&mut sim, 2.0, &full());
        assert!(sim.held(other).is_none());
        assert_eq!(place(&sim, other), there);
        assert!((place(&sim, held).translation.vector - here.translation.vector).norm() > 1.0, "car {held} drives off");
    }
}

/// In a replay a car is away by the moment shown, not by now: held then and back since, and the reverse. Live, by now.
#[test]
fn a_replay_has_the_car_away_when_it_was() {
    let mut sim = Sim::new();
    run(&mut sim, 1.0, &full());
    let t = sim.ticks as f64 * DT;
    sim.hold(0, RESET);
    let mut rewind = crate::replay::Rewind::default();
    rewind.view = Some(crate::car_view::live_view(&sim.cars[0]));
    let mut away = |sim: &Sim, active, at| {
        (rewind.active, rewind.head.t) = (active, at);
        rewind.away(sim, 0)
    };
    assert!(away(&sim, false, t - 0.5), "held now");
    assert!(!away(&sim, true, t - 0.5), "held now, not then");
    assert!(away(&sim, true, t + 0.5));
    run(&mut sim, 4.0, &full());
    assert!(!away(&sim, false, t + 0.5), "back since");
    assert!(away(&sim, true, t + 0.5), "held then, not now");
    assert!(!away(&sim, true, t + 3.5));
}

/// A hold whose seconds count from a tick still to come: 3 until then, and the car off the road all the while. The reset
/// key does nothing in it, and a restart ends it.
#[test]
fn a_count_may_begin_later() {
    let mut sim = Sim::new();
    sim.reset_in_place(0);
    sim.hold_from(0, EARLY, sim.ticks + 2000);
    let (at, resets) = (sim.cars[0].car.chassis_pose(), sim.cars[0].resets);
    let count = |sim: &Sim| sim.held(0).map(|h| h.count(sim.ticks));
    for left in [3, 3, 3, 3, 3, 3, 2, 2, 1, 1] {
        assert_eq!(count(&sim), Some(left), "at {}", sim.ticks);
        sim.reset_in_place(0);
        run(&mut sim, 0.5, &full());
    }
    assert_eq!((sim.cars[0].car.chassis_pose(), sim.cars[0].resets), (at, resets));
    assert_eq!(count(&sim), None);
    sim.hold_from(0, EARLY, sim.ticks + 2000);
    sim.teleport(0, [5.0, 5.0], 0.0);
    assert_eq!(count(&sim), None);
}
