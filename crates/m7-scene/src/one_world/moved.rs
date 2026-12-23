//! What has moved: the faces with a pushed node, where they are now, beside the pieces that
//! hold every face where the scene put it.
//!
//! The list (`Moved`) is never changed once made. A push (`SceneTerrain::push`) makes the next
//! one and hands it over whole: new only in the blocks its nodes' faces leave or enter, the
//! rest shared with the one before, so that a push costs the same late in a drive as early.
//! A reading compares one number, and a thread takes the lock once after another thread's
//! push, to pick up the new list. Swapping the list with no lock at all would need unsafe
//! code or a new dependency.

use super::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

/// The side of a block of the list [cells]: what one push makes anew is whole blocks (16 m,
/// chosen: a crash's dent, about 10 m long at 1 m deep, meets two to four of them).
const BLOCK: i32 = 8;
/// The blocks along a piece.
const PER_PIECE: i32 = N as i32 / BLOCK;
/// A moved face is listed in the cells within this of it [m] (over the rounding of its
/// corners to `f32`, 0.03 mm at a piece's far side).
const ROUND: f64 = 1e-3;

/// A node of a line that bends, and where it is pushed to along the line's left normal [m].
#[derive(Clone, Copy, Debug)]
pub struct Push {
    pub line: u32,
    pub node: usize,
    pub to: f64,
}

/// A solid face as a body meets it: as the scene built it, and where it is now.
pub struct Met<'a> {
    /// The face as built (its piece's frame).
    pub tri: &'a Tri,
    /// The corner of its piece.
    pub o: [f64; 2],
    now: Option<&'a [[f64; 3]; 3]>,
}

impl<'a> Met<'a> {
    pub(super) fn still(tri: &'a Tri, o: [f64; 2]) -> Met<'a> {
        Met { tri, o, now: None }
    }

    /// Its corners where they are now (world frame).
    pub fn corners(&self) -> [[f64; 3]; 3] {
        match self.now {
            Some(q) => *q,
            None => corners(self.tri, self.o),
        }
    }
}

/// Which face: its line, the lowest node it moves with, and its place among that node's
/// faces as made (`faces_of`).
type Id = (u32, u32, u32);

/// A line and a node of it.
type Node = (u32, u32);

/// A face with a pushed node.
struct Face {
    id: Id,
    built: Tri,
    now: Tri,
    /// `now`'s corners in the world frame, unrounded.
    at: [[f64; 3]; 3],
}

/// What has moved over `BLOCK` x `BLOCK` cells: from them, and to them.
pub(super) struct Block {
    /// The pushed nodes (line, node) of the faces built over these cells, in order: such a
    /// face is passed over in its piece.
    left: Vec<Node>,
    /// The moved faces over these cells now.
    faces: Vec<Arc<Face>>,
    all: Listed,
    readable: Listed,
}

/// The blocks of one piece, row by row along x (`None`: nothing moved from or to there).
type Sheet = Vec<Option<Arc<Block>>>;

/// The faces that have moved, in the cells they cover now: the pieces with any, in the order
/// of their keys.
pub(super) struct Moved {
    pub(super) pieces: Vec<((i32, i32), Arc<Sheet>)>,
}

/// The blocks of one piece a push renews: the nodes whose faces leave each, the faces it gets.
type Renewed = BTreeMap<(i32, i32), (Vec<Node>, Vec<Arc<Face>>)>;

/// One cell of the list.
#[derive(Clone, Copy)]
pub(super) struct Here<'a> {
    block: &'a Block,
    cell: usize,
}

/// A list and its stamp: 0 for none (nothing has moved), else a number no other list has.
type Handed = (u64, Option<Arc<Moved>>);

/// The list as handed over, and its stamp to compare without the lock.
#[derive(Default)]
pub(super) struct Hand {
    stamp: AtomicU64,
    list: Mutex<Handed>,
}

/// The stamp of the next list made, of any world.
static NEXT: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The list this thread last read.
    static SEEN: RefCell<Handed> = const { RefCell::new((0, None)) };
}

impl Hand {
    fn lock(&self) -> std::sync::MutexGuard<'_, Handed> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hand `list` over (the lock held by the one who made it).
    fn give(&self, held: &mut Handed, list: Option<Moved>) {
        let stamp = match list {
            Some(_) => NEXT.fetch_add(1, Ordering::Relaxed),
            None => 0,
        };
        *held = (stamp, list.map(Arc::new));
        SEEN.with(|s| *s.borrow_mut() = held.clone());
        self.stamp.store(stamp, Ordering::Release);
    }

    /// Nothing has moved any more: `reset` puts the nodes back, and no push comes between.
    pub(super) fn clear(&self, reset: impl FnOnce()) {
        let mut held = self.lock();
        reset();
        self.give(&mut held, None);
    }

    /// `f` of the list as it stands (`None`: nothing has moved). `f` reads no other ground.
    #[inline]
    fn seen<R>(&self, f: impl FnOnce(Option<&Arc<Moved>>) -> R) -> R {
        let stamp = self.stamp.load(Ordering::Acquire);
        if stamp == 0 {
            return f(None);
        }
        SEEN.with(|s| {
            if s.borrow().0 != stamp {
                *s.borrow_mut() = self.lock().clone();
            }
            f(s.borrow().1.as_ref())
        })
    }

    #[inline]
    pub(super) fn with<R>(&self, f: impl FnOnce(Option<&Moved>) -> R) -> R {
        self.seen(|m| f(m.map(|m| &**m)))
    }

    /// The list as it stands, to keep while other ground is read.
    pub(super) fn held(&self) -> Option<Arc<Moved>> {
        self.seen(|m| m.cloned())
    }
}

impl Moved {
    /// The world's cell (i, k), if anything has moved from or to its block.
    #[inline]
    pub(super) fn at(&self, i: i32, k: i32) -> Option<Here<'_>> {
        let b = [i, k].map(|v| v.div_euclid(BLOCK));
        let key = (b[0].div_euclid(PER_PIECE), b[1].div_euclid(PER_PIECE));
        let p = self.pieces.binary_search_by_key(&key, |p| p.0).ok()?;
        let block = self.pieces[p].1[slot((b[0], b[1]))].as_deref()?;
        let cell = (k.rem_euclid(BLOCK) * BLOCK + i.rem_euclid(BLOCK)) as usize;
        Some(Here { block, cell })
    }

    /// Whether face `t` of the piece with corner `o` has moved.
    pub(super) fn has(&self, t: &Tri, o: [f64; 2]) -> bool {
        // (asked where its middle was built)
        let [i, k] = middle_cell(&corners(t, o));
        t.bend.is_some() && self.at(i, k).is_some_and(|h| h.has(t))
    }

    /// Every moved face whose middle is over piece `key` now, once.
    pub(super) fn over(&self, key: (i32, i32), mut f: impl FnMut(&Met)) {
        let o = [key.0 as f64 * PIECE, key.1 as f64 * PIECE];
        let Ok(p) = self.pieces.binary_search_by_key(&key, |p| p.0) else {
            return;
        };
        for (n, block) in self.pieces[p].1.iter().enumerate() {
            for face in block.iter().flat_map(|b| &b.faces) {
                let [i, k] = middle_cell(&face.at).map(|v| v.div_euclid(BLOCK));
                let here = (i.div_euclid(PER_PIECE), k.div_euclid(PER_PIECE)) == key;
                if here && slot((i, k)) == n {
                    f(&face.met(o));
                }
            }
        }
    }
}

impl<'a> Here<'a> {
    /// Whether a face the piece lists in this cell has moved: it is in this list then, not
    /// where it was built.
    #[inline]
    pub(super) fn has(&self, t: &Tri) -> bool {
        t.bend.is_some_and(|b| {
            b.node
                .iter()
                .any(|&n| self.block.left.binary_search(&(b.line, n)).is_ok())
        })
    }

    /// The moved faces a reading can land on in this cell, where they are now (in the frame
    /// of the piece holding the cell).
    #[inline]
    pub(super) fn readable(self) -> impl Iterator<Item = &'a Tri> {
        let b = self.block;
        b.readable
            .of(self.cell)
            .iter()
            .map(move |&j| &b.faces[j as usize].now)
    }

    /// The moved faces meeting this cell, `o` the corner of its piece.
    pub(super) fn all(self, o: [f64; 2]) -> impl Iterator<Item = Met<'a>> {
        let b = self.block;
        b.all
            .of(self.cell)
            .iter()
            .map(move |&j| b.faces[j as usize].met(o))
    }
}

/// The world's cell the middle of corners `q` is over.
fn middle_cell(q: &[[f64; 3]; 3]) -> [i32; 2] {
    [0, 2].map(|a| ((q[0][a] + q[1][a] + q[2][a]) / 3.0 / CELL).floor() as i32)
}

/// The place of block `b` in its piece's sheet.
#[inline]
fn slot(b: (i32, i32)) -> usize {
    (b.1.rem_euclid(PER_PIECE) * PER_PIECE + b.0.rem_euclid(PER_PIECE)) as usize
}

impl Face {
    fn met(&self, o: [f64; 2]) -> Met<'_> {
        Met {
            tri: &self.built,
            o,
            now: Some(&self.at),
        }
    }
}

/// A face's corners in the world frame, `o` its piece's corner.
fn corners(t: &Tri, o: [f64; 2]) -> [[f64; 3]; 3] {
    t.p.map(|v| [v[0] as f64 + o[0], v[1] as f64, v[2] as f64 + o[1]])
}

/// Corners moved level, each by its own push (x, z).
fn pushed_by(mut q: [[f64; 3]; 3], by: &[[f64; 2]; 3]) -> [[f64; 3]; 3] {
    for (v, d) in q.iter_mut().zip(by) {
        v[0] += d[0];
        v[2] += d[1];
    }
    q
}

/// The world's cells [i0, i1, k0, k1] that corners `q` cover.
fn cells_of(q: &[[f64; 3]; 3]) -> [i32; 4] {
    let b = bbox(&q.map(|v| [v[0], v[2]]));
    let c = |v: f64| (v / CELL).floor() as i32;
    [
        c(b[0] - ROUND),
        c(b[1] + ROUND),
        c(b[2] - ROUND),
        c(b[3] + ROUND),
    ]
}

/// The blocks over the cells `c`.
fn blocks_of(c: [i32; 4]) -> impl Iterator<Item = (i32, i32)> {
    let c = c.map(|v| v.div_euclid(BLOCK));
    (c[2]..=c[3]).flat_map(move |k| (c[0]..=c[1]).map(move |i| (i, k)))
}

impl Block {
    fn new(key: (i32, i32), left: Vec<Node>, faces: Vec<Arc<Face>>) -> Block {
        let spans: Vec<[usize; 4]> = faces
            .iter()
            .map(|f| {
                let c = cells_of(&f.at);
                let of = |v: i32, b: i32| (v - b * BLOCK).clamp(0, BLOCK - 1) as usize;
                [
                    of(c[0], key.0),
                    of(c[1], key.0),
                    of(c[2], key.1),
                    of(c[3], key.1),
                ]
            })
            .collect();
        let list = |keep: &dyn Fn(&Tri) -> bool| {
            let mut per: Vec<(u32, u32)> = Vec::new();
            for (j, s) in spans.iter().enumerate() {
                if keep(&faces[j].now) {
                    for k in s[2]..=s[3] {
                        per.extend(
                            (s[0]..=s[1]).map(|i| ((k * BLOCK as usize + i) as u32, j as u32)),
                        );
                    }
                }
            }
            per.sort_unstable();
            Listed::new((BLOCK * BLOCK) as usize, &per)
        };
        let (all, readable) = (list(&|_| true), list(&Tri::readable));
        Block {
            left,
            faces,
            all,
            readable,
        }
    }
}

impl SceneTerrain {
    /// Push nodes to where they are to be, all at once: from here on every reading, on this
    /// thread and any other, finds their faces there and no longer where they were.
    pub fn push(&self, to: &[Push]) {
        let w = self.world();
        let lines = &w.rails;
        let mut held = w.hand.lock();
        // (each node's place before)
        let mut before: BTreeMap<Node, f64> = BTreeMap::new();
        for p in to {
            let line = lines.get(p.line as usize);
            if let Some(n) = line.and_then(|l| l.dent.get(p.node)) {
                let was = f32::from_bits(n.swap((p.to as f32).to_bits(), Ordering::Relaxed));
                before.entry((p.line, p.node as u32)).or_insert(was as f64);
            }
        }
        if before.is_empty() {
            return;
        }
        let now = |line: u32, k: u32| lines[line as usize].dent(k as usize);
        let was = |line: u32, k: u32| before.get(&(line, k)).copied().unwrap_or(now(line, k));

        // The faces of those nodes (a face's nodes are one apart at most), made again from the
        // line alone (`faces_of`), no piece asked: where they leave, and where they are.
        let firsts: BTreeSet<Node> = before
            .keys()
            .flat_map(|&(l, k)| [(l, k.saturating_sub(1)), (l, k)])
            .collect();
        let mut ids: Vec<Id> = Vec::new();
        // (the blocks to renew, by piece: the nodes that leave them, the faces they get)
        let mut fresh: BTreeMap<(i32, i32), Renewed> = BTreeMap::new();
        let piece_of = |b: (i32, i32)| (b.0.div_euclid(PER_PIECE), b.1.div_euclid(PER_PIECE));
        for (line, first) in firsts {
            let l = &lines[line as usize];
            let k = first as usize;
            for (nth, s) in faces_of(line, l, k..=k).iter().enumerate() {
                let node = s.bend.expect("a face that bends").node;
                if !node.iter().any(|&n| before.contains_key(&(line, n))) {
                    continue;
                }
                let id = (line, first, nth as u32);
                ids.push(id);
                let pushed = |d: &dyn Fn(u32, u32) -> f64| {
                    node.map(|n| {
                        let (d, nl) = (d(line, n), l.nl[n as usize]);
                        [nl[0] * d, nl[1] * d]
                    })
                };
                let (old, new) = (pushed(&was), pushed(&now));
                // (moved: a node of it is dented, whichever way that takes it, `Here::has`)
                let dented: Vec<Node> = node
                    .iter()
                    .filter(|&&n| now(line, n) != 0.0)
                    .map(|&n| (line, n))
                    .collect();
                for b in blocks_of(cells_of(&s.p)) {
                    let (left, _) = fresh.entry(piece_of(b)).or_default().entry(b).or_default();
                    left.extend(&dented);
                }
                for b in blocks_of(cells_of(&pushed_by(s.p, &old))) {
                    fresh.entry(piece_of(b)).or_default().entry(b).or_default();
                }
                if dented.is_empty() {
                    continue;
                }
                let q = pushed_by(s.p, &new);
                // (one copy per piece it covers: a piece's frame is its corner)
                let mut last: Option<([f64; 2], Arc<Face>)> = None;
                for b in blocks_of(cells_of(&q)) {
                    let key = piece_of(b);
                    let o = [key.0 as f64 * PIECE, key.1 as f64 * PIECE];
                    let face = match &last {
                        Some((at, f)) if *at == o => f.clone(),
                        _ => {
                            let built = make(o, s.p, s, plane_of(&s.p), false);
                            let at = pushed_by(corners(&built, o), &new);
                            let (p, plane) = from_corner(o, &at);
                            let now = Tri { p, plane, ..built };
                            Arc::new(Face { id, built, now, at })
                        }
                    };
                    last = Some((o, face.clone()));
                    fresh
                        .entry(key)
                        .or_default()
                        .entry(b)
                        .or_default()
                        .1
                        .push(face);
                }
            }
        }

        // The next list: the old one's sheets but for the renewed ones, and theirs the old
        // blocks but for the renewed ones.
        let mut pieces = held.1.as_ref().map_or(Vec::new(), |m| m.pieces.clone());
        for (key, renewed) in fresh {
            let found = pieces.binary_search_by_key(&key, |p| p.0);
            let mut sheet = match found {
                Ok(n) => Sheet::clone(&pieces[n].1),
                Err(_) => vec![None; (PER_PIECE * PER_PIECE) as usize],
            };
            for (b, (mut left, mut faces)) in renewed {
                let place = &mut sheet[slot(b)];
                if let Some(old) = place.take() {
                    left.extend(old.left.iter().filter(|n| !before.contains_key(*n)));
                    let stays = |f: &&Arc<Face>| ids.binary_search(&f.id).is_err();
                    faces.extend(old.faces.iter().filter(stays).cloned());
                }
                left.sort_unstable();
                left.dedup();
                faces.sort_unstable_by_key(|f| f.id);
                if !(left.is_empty() && faces.is_empty()) {
                    *place = Some(Arc::new(Block::new(b, left, faces)));
                }
            }
            match (found, sheet.iter().any(Option::is_some)) {
                (Ok(n), true) => pieces[n].1 = Arc::new(sheet),
                (Ok(n), false) => drop(pieces.remove(n)),
                (Err(n), true) => pieces.insert(n, (key, Arc::new(sheet))),
                (Err(_), false) => (),
            }
        }
        let list = (!pieces.is_empty()).then_some(Moved { pieces });
        w.hand.give(&mut held, list);
        // (after the list: who sees the new count finds the new faces)
        w.dents_made.fetch_add(1, Ordering::Release);
    }
}
