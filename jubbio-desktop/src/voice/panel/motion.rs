//! The tiles of the grid move like the web's `AnimatedVoiceTile` (framer `layout`, `AnimatePresence mode="popLayout"`,
//! `initial={false}`): a new tile fades in over 180 ms while growing from 96 % to its size over 280 ms; a tile whose
//! size changes eases to the new size over 280 ms (the others follow in the flow); a tile that leaves is taken out of the
//! flow at once and stays where it was, fading and shrinking to 96 % over 140 ms.
use super::Tile;
use crate::voice::motion::cubic_bezier;
use gpui::{Bounds, Pixels};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const LAYOUT: Duration = Duration::from_millis(280);
const FADE_IN: Duration = Duration::from_millis(180);
const FADE_OUT: Duration = Duration::from_millis(140);
const ENTER_SCALE: f32 = 0.96;

struct Cell {
    from: (f32, f32),
    to: (f32, f32),
    since: Instant,
    /// When a tile that arrived after the first frame appeared (it fades in from here).
    born: Option<Instant>,
}

/// A tile that left: where it was, what it looked like, when it went.
pub struct Ghost {
    pub tile: Tile,
    pub bounds: Bounds<Pixels>,
    pub since: Instant,
}

#[derive(Default)]
pub struct TileMotion {
    cells: HashMap<String, Cell>,
    last_tiles: HashMap<String, Tile>,
    ghosts: Vec<Ghost>,
    /// The first frame of a room shows its tiles as they are (`initial={false}`).
    initialized: bool,
}

fn ease(t: f32) -> f32 {
    cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

impl TileMotion {
    /// The grid is not on screen (focus layout, another page): the next time it shows, its tiles appear without a transition.
    pub fn reset(&mut self) {
        self.cells.clear();
        self.last_tiles.clear();
        self.ghosts.clear();
        self.initialized = false;
    }

    /// Called every frame the grid is drawn with the tiles and the size each wants now.
    pub fn update(&mut self, tiles: &[Tile], sizes: &[(f32, f32)], now: Instant) {
        // tiles that left since the last frame stay behind as ghosts, where the last frame put them
        let present: std::collections::HashSet<&str> = tiles.iter().map(|tile| tile.key.as_str()).collect();
        let gone: Vec<String> = self.cells.keys().filter(|key| !present.contains(key.as_str())).cloned().collect();
        for key in gone {
            self.cells.remove(&key);
            let tile = self.last_tiles.remove(&key);
            let bounds = crate::ui::anchor::bounds(&format!("voice-cell-{key}"));
            if let (Some(tile), Some(bounds)) = (tile, bounds) {
                self.ghosts.push(Ghost { tile, bounds, since: now });
            }
        }
        self.ghosts.retain(|ghost| now.duration_since(ghost.since) < FADE_OUT);

        for (tile, &target) in tiles.iter().zip(sizes) {
            match self.cells.get_mut(&tile.key) {
                Some(cell) => {
                    if cell.to != target {
                        let current = Self::size_of_cell(cell, now);
                        cell.from = current;
                        cell.to = target;
                        cell.since = now;
                    }
                }
                None => {
                    let settled = now - LAYOUT;
                    let cell = if self.initialized {
                        Cell { from: (target.0 * ENTER_SCALE, target.1 * ENTER_SCALE), to: target, since: now, born: Some(now) }
                    } else {
                        Cell { from: target, to: target, since: settled, born: None }
                    };
                    self.cells.insert(tile.key.clone(), cell);
                }
            }
        }
        self.last_tiles = tiles.iter().map(|tile| (tile.key.clone(), tile.clone())).collect();
        self.initialized = true;
    }

    fn size_of_cell(cell: &Cell, now: Instant) -> (f32, f32) {
        let t = (now.duration_since(cell.since).as_secs_f32() / LAYOUT.as_secs_f32()).clamp(0.0, 1.0);
        let e = ease(t);
        (cell.from.0 + (cell.to.0 - cell.from.0) * e, cell.from.1 + (cell.to.1 - cell.from.1) * e)
    }

    /// The size the cell of `key` has right now.
    pub fn size(&self, key: &str, now: Instant) -> Option<(f32, f32)> {
        self.cells.get(key).map(|cell| Self::size_of_cell(cell, now))
    }

    /// 0 → 1 while a new tile fades in; 1 for every other.
    pub fn opacity(&self, key: &str, now: Instant) -> f32 {
        self.cells
            .get(key)
            .and_then(|cell| cell.born)
            .map_or(1.0, |born| (now.duration_since(born).as_secs_f32() / FADE_IN.as_secs_f32()).clamp(0.0, 1.0))
    }

    pub fn ghosts(&self) -> &[Ghost] {
        &self.ghosts
    }

    /// How far a ghost has faded (0 = just left, 1 = gone) and its size at that moment (it shrinks to 96 %).
    pub fn ghost_progress(ghost: &Ghost, now: Instant) -> f32 {
        (now.duration_since(ghost.since).as_secs_f32() / FADE_OUT.as_secs_f32()).clamp(0.0, 1.0)
    }

    pub fn enter_scale() -> f32 {
        ENTER_SCALE
    }

    /// Whether anything is still moving (the grid repaints every frame until it is not).
    pub fn busy(&self, now: Instant) -> bool {
        !self.ghosts.is_empty()
            || self.cells.values().any(|cell| {
                now.duration_since(cell.since) < LAYOUT || cell.born.is_some_and(|born| now.duration_since(born) < FADE_IN)
            })
    }
}
