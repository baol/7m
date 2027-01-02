//! A tone with a place in the world: what sounds now and where from (`PlacedTone`), set by whoever makes the
//! sound; here it becomes louder near its place and comes from the side its place is on. One at a time.
//!
//! It is heard as from the nearest of the players' views: falling with the distance as from a small source in the open
//! (half at twice as far), and louder in the ear on its side. Two loudspeakers do not tell before from behind, so a place behind
//! the camera sounds as one in front. It follows the Sound switch, and is silent while the game is paused, in a replay too.

use super::{load, store, EngineAudio};
use bevy::audio::{AddAudioSource, ChannelCount, SampleRate, Source};
use bevy::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Loudness beside the engine's 0.18 and the tyres' 0.22: an estimate, over every car's engine at
/// full throttle beside the start's pole (a test).
const VOLUME: f32 = 0.7;
/// Within this distance a tone is at its full loudness [m] (a choice: a start's pole stands about 5 m from the middle of its box).
const FULL_WITHIN: f32 = 8.0;
/// What the ear away from it hears of a tone straight to the side (a choice, as the ground's voices have 0.55: a tone
/// is to be placed, a wheel only told from the others).
const FAR_EAR: f32 = 0.35;
/// How long a tone takes to rise and to fall [s], so that it does not click.
const EDGE_S: f32 = 0.004;
/// The tone's second and third harmonics beside its first: by ear, a small loudspeaker outdoors.
const HARMONICS: [f32; 2] = [0.3, 0.15];

/// A tone to be heard: its number (not 0, and another than the one before it had), pitch [Hz], length [s], and where it is
/// (world x, y, z [m]). It is begun once and played to its end, and cut short when it is taken away before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sounding {
    pub n: u32,
    pub hz: f64,
    pub s: f64,
    pub at: [f64; 3],
}

#[derive(Resource, Default)]
pub struct PlacedTone(pub Option<Sounding>);

pub struct PlacedTonePlugin;

impl Plugin for PlacedTonePlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<ToneSound>()
            .init_resource::<PlacedTone>()
            .add_systems(Startup, start)
            .add_systems(Update, feed.after(crate::Stage::Camera));
    }
}

/// For the audio thread: the tone's number (0: silent; written last), its pitch, its length, and its loudness left and right.
#[derive(Default)]
struct Params {
    n: AtomicU32,
    hz: AtomicU32,
    s: AtomicU32,
    gain: [AtomicU32; 2],
}

#[derive(Resource)]
struct ToneAudio(Arc<Params>);

#[derive(Asset, TypePath)]
struct ToneSound(Arc<Params>);

fn start(mut commands: Commands, mut sounds: ResMut<Assets<ToneSound>>) {
    let params = Arc::new(Params::default());
    commands.spawn(AudioPlayer(sounds.add(ToneSound(params.clone()))));
    commands.insert_resource(ToneAudio(params));
}

/// A tone at `at` as heard from the nearest of `ears` (where each is, and which way its right is): left and right, 1 at
/// full loudness.
fn heard(at: Vec3, ears: impl Iterator<Item = (Vec3, Vec3)>) -> [f32; 2] {
    let near = ears.map(|(p, right)| (at - p, right)).min_by(|a, b| a.0.length().total_cmp(&b.0.length()));
    let Some((to, right)) = near else {
        return [0.0; 2];
    };
    let level = FULL_WITHIN / to.length().max(FULL_WITHIN);
    let side = to.normalize_or_zero().dot(right);
    [side, -side].map(|away| level * (1.0 - (1.0 - FAR_EAR) * away.max(0.0)))
}

fn feed(
    tone: Res<PlacedTone>,
    audio: Res<EngineAudio>,
    to: Res<ToneAudio>,
    flags: Res<crate::UiFlags>,
    views: Query<&Transform, With<crate::camera::MainCamera>>,
) {
    let Some(s) = tone.0.filter(|_| !(audio.muted || flags.paused || flags.frozen)) else {
        to.0.n.store(0, Ordering::Release);
        return;
    };
    let at = crate::origin::to_render(s.at[0], s.at[1], s.at[2]);
    let gain = heard(at, views.iter().map(|v| (v.translation, *v.right())));
    to.0.gain.iter().zip(gain).for_each(|(a, g)| store(a, g));
    store(&to.0.hz, s.hz as f32);
    store(&to.0.s, s.s as f32);
    to.0.n.store(s.n, Ordering::Release);
}

struct ToneDecoder {
    params: Arc<Params>,
    sample_rate: u32,
    /// The tone begun last, and its pitch.
    begun: u32,
    hz: f32,
    /// Samples the tone still has.
    samples: u32,
    phase: f32,
    edge: f32,
    gain: [f32; 2],
    target: [f32; 2],
    counter: u32,
    pending: Option<f32>,
}

impl Iterator for ToneDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.pending.take() {
            return Some(r);
        }
        let fs = self.sample_rate as f32;
        if self.counter == 0 {
            let n = self.params.n.load(Ordering::Acquire);
            self.target = std::array::from_fn(|i| load(&self.params.gain[i]));
            if n == 0 {
                self.samples = 0;
            } else if n != self.begun {
                self.begun = n;
                self.hz = load(&self.params.hz);
                self.samples = (load(&self.params.s) * fs) as u32;
                if self.edge == 0.0 {
                    (self.gain, self.phase) = (self.target, 0.0);
                }
            }
        }
        self.counter = (self.counter + 1) % 64;
        let step = 1.0 / (EDGE_S * fs);
        if self.samples > 0 {
            self.samples -= 1;
            self.edge = (self.edge + step).min(1.0);
        } else {
            self.edge = (self.edge - step).max(0.0);
        }
        if self.edge == 0.0 {
            self.pending = Some(0.0);
            return Some(0.0);
        }
        self.phase = (self.phase + self.hz / fs).fract();
        let p = self.phase * std::f32::consts::TAU;
        let [b, c] = HARMONICS;
        let s = (p.sin() + b * (2.0 * p).sin() + c * (3.0 * p).sin()) / (1.0 + b + c) * self.edge * VOLUME;
        for (g, t) in self.gain.iter_mut().zip(self.target) {
            *g += (t - *g) * 0.002;
        }
        self.pending = Some(s * self.gain[1]);
        Some(s * self.gain[0])
    }
}

impl Source for ToneDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.sample_rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for ToneSound {
    type Decoder = ToneDecoder;

    fn decoder(&self) -> ToneDecoder {
        ToneDecoder {
            params: self.0.clone(),
            sample_rate: 44_100,
            begun: 0,
            hz: 0.0,
            samples: 0,
            phase: 0.0,
            edge: 0.0,
            gain: [0.0; 2],
            target: [0.0; 2],
            counter: 0,
            pending: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn ask(p: &Params, n: u32, hz: f32, s: f32) {
        store(&p.hz, hz);
        store(&p.s, s);
        p.n.store(n, Ordering::Release);
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// `s` seconds of the decoder, left and right.
    fn render(d: &mut ToneDecoder, s: f32) -> [Vec<f32>; 2] {
        let mut out = [Vec::new(), Vec::new()];
        for _ in 0..(s * 44_100.0) as usize {
            out.iter_mut().for_each(|o| o.push(d.next().unwrap()));
        }
        out
    }

    /// Louder near by, half at twice the distance, in the ear on its side, alike before and behind, and from the nearer
    /// of two views alone.
    #[test]
    fn a_tone_comes_from_its_place() {
        let ear = |x: f32| (Vec3::new(x, 0.0, 0.0), Vec3::X);
        let one = |at: Vec3| heard(at, [ear(0.0)].into_iter());
        assert_eq!(one(Vec3::new(0.0, 0.0, -5.0)), [1.0, 1.0]);
        assert_eq!(one(Vec3::new(0.0, 0.0, 5.0)), [1.0, 1.0], "behind");
        let [l, r] = one(Vec3::new(6.0, 0.0, 0.0));
        assert!(r == 1.0 && (l - FAR_EAR).abs() < 1e-6, "on the right: {l} {r}");
        let [l, r] = one(Vec3::new(-6.0, 0.0, 0.0));
        assert!(l == 1.0 && (r - FAR_EAR).abs() < 1e-6, "on the left: {l} {r}");
        let (near, far) = (one(Vec3::new(0.0, 0.0, -20.0)), one(Vec3::new(0.0, 0.0, -40.0)));
        assert!((near[0] - 2.0 * far[0]).abs() < 1e-6 && near[0] < 1.0);
        let two = heard(Vec3::new(30.0, 0.0, -9.0), [ear(0.0), ear(30.0)].into_iter());
        assert_eq!(two, heard(Vec3::new(30.0, 0.0, -9.0), [ear(30.0)].into_iter()));
        assert_eq!(heard(Vec3::ZERO, std::iter::empty()), [0.0; 2]);
    }

    /// A tone is played once and to its end while it is asked for; once taken away (a pause) it is over at once, and
    /// asked for again (after the pause) it does not begin anew; no step
    /// of it clicks, and nothing is allocated for it on the audio thread.
    #[test]
    fn a_tone_has_its_length_and_its_edges() {
        let p = Arc::new(Params::default());
        p.gain.iter().for_each(|g| store(g, 1.0));
        let mut d = ToneSound(p.clone()).decoder();
        assert!(render(&mut d, 0.05)[0].iter().all(|v| *v == 0.0));
        ask(&p, 7, 800.0, 0.1);
        let x = &render(&mut d, 0.3)[0];
        let loud = |x: &[f32]| x.iter().rposition(|v| *v != 0.0).map_or(0.0, |k| k as f32 / 44_100.0);
        assert!((loud(x) - 0.1 - EDGE_S).abs() < 0.003, "{}", loud(x));
        // (the steepest a sine of this pitch and its harmonics gets, and the edge's own step)
        let steep = VOLUME * std::f32::consts::TAU * 800.0 / 44_100.0 * 1.5 + VOLUME / (EDGE_S * 44_100.0);
        assert!(x.windows(2).all(|w| (w[1] - w[0]).abs() < steep) && x.iter().all(|v| v.abs() <= VOLUME));
        ask(&p, 8, 1600.0, 0.7);
        let before = crate::alloc_count::here();
        assert!((0..8_820).filter_map(|_| d.next()).sum::<f32>().is_finite());
        assert_eq!(crate::alloc_count::here(), before, "allocations in the audio callback");
        ask(&p, 0, 1600.0, 0.7);
        assert!(loud(&render(&mut d, 0.1)[0]) < 0.01);
        ask(&p, 8, 1600.0, 0.7);
        assert_eq!(loud(&render(&mut d, 0.1)[0]), 0.0);
    }

    /// From a start box (the pole 6 m to the side, the camera 11 m back; in the cockpit it is nearer) a tone is louder than the engine of
    /// any car at full throttle.
    #[test]
    fn a_tone_is_clear_over_the_engine() {
        let p = Arc::new(Params::default());
        let gain = heard(Vec3::new(6.0, 3.0, 0.0), [(Vec3::new(0.0, 2.0, 11.0), Vec3::X)].into_iter());
        p.gain.iter().zip(gain).for_each(|(a, g)| store(a, g));
        ask(&p, 1, 800.0, 0.2);
        let [l, r] = render(&mut ToneSound(p).decoder(), 0.19);
        assert!(rms(&l) < 0.8 * rms(&r), "the pole is on the right");
        let tone = ((rms(&l).powi(2) + rms(&r).powi(2)) / 2.0).sqrt();
        let mut loudest = 0.0f32;
        for kind in crate::cars::CarKind::all() {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, kind);
            let e = Arc::new(super::super::EngineParams::default());
            // (With a turbocharger: at 90,000 turns a minute and 0.8 bar, about full boost.)
            let (rotor, boost) = if kind.params().engine.turbo.is_some() { (90_000.0, 80_000.0) } else { (0.0, 0.0) };
            let now = super::super::Running { rpm: 4000.0, throttle: 1.0, rotor, boost };
            super::super::store_engine(&e, &sim.cars[0], &now);
            store(&e.volume, kind.voice().volume);
            let engine: Vec<f32> = super::super::EngineSound { params: e }.decoder().take(44_100).collect();
            let engine = rms(&engine[22_050..]);
            eprintln!("{}: tone {tone:.3}, engine {engine:.3}", kind.key());
            loudest = loudest.max(engine);
        }
        assert!(tone > loudest, "tone {tone:.3}, engine {loudest:.3}");
    }

    /// Nothing is heard with the sound off, nor while the game is paused or held for notes; and nothing without a tone.
    #[test]
    fn it_follows_the_sound_switch_and_the_pause() {
        let tone = Some(Sounding { n: 5, hz: 800.0, s: 0.1, at: [3.0, 1.0, 0.0] });
        for (tone, muted, paused, frozen, n) in [
            (tone, false, false, false, 5),
            (tone, true, false, false, 0),
            (tone, false, true, false, 0),
            (tone, false, false, true, 0),
            (None, false, false, false, 0),
        ] {
            let mut w = World::new();
            let p = Arc::new(Params::default());
            ask(&p, 3, 300.0, 1.0);
            w.insert_resource(PlacedTone(tone));
            w.insert_resource(EngineAudio { params: default(), muted });
            w.insert_resource(ToneAudio(p.clone()));
            w.insert_resource(crate::UiFlags { help: false, paused, autodrive: false, frozen, waiting: false });
            w.run_system_once(feed).unwrap();
            assert_eq!(p.n.load(Ordering::Acquire), n, "muted {muted}, paused {paused}, frozen {frozen}");
        }
    }
}
