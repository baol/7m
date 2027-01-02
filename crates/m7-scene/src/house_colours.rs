//! The colours of the houses whose colour the map gives in a word. A brick holds the word as its number ([`COLOURS`]);
//! the shade is ours and stands in a file the game reads at its start (`assets/houses/colours.ron`, which says what the
//! shades rest on). It is laid on a brick's map in memory, before the brick is joined ([`Shades::lay`]).
//!
//! A colour in figures stays. (One whose figures are a word's own number says the same as the word, and is taken for it.)

use m7_osm_format::{key, Brick, COLOURS};
use serde::Deserialize;
use std::collections::BTreeMap;

type Rgb = (u8, u8, u8);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    word: String,
    wall: Rgb,
    roof: Rgb,
}

/// A wall's and a roof's shade by the number of the word. Empty (the default): no word has one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shades(BTreeMap<i32, [i32; 2]>);

impl Shades {
    /// The file's text, read: each word of the map once, or what is wrong.
    pub fn read(text: &str) -> Result<Shades, String> {
        let written: Vec<Written> = ron::from_str(text).map_err(|e| e.to_string())?;
        let number = |c: Rgb| i32::from_be_bytes([0, c.0, c.1, c.2]);
        let mut shades = BTreeMap::new();
        for w in written {
            let said = COLOURS.iter().find(|c| c.0 == w.word).ok_or_else(|| format!("\"{}\" is no word for a colour that is read from the map", w.word))?.1;
            if shades.insert(said, [number(w.wall), number(w.roof)]).is_some() {
                return Err(format!("the colour \"{}\" is there twice", w.word));
            }
        }
        match COLOURS.iter().find(|c| !shades.contains_key(&c.1)) {
            Some(c) => Err(format!("the word \"{}\" is missing", c.0)),
            None => Ok(Shades(shades)),
        }
    }

    /// Whether a house of `map` has a colour in a word: [`Shades::lay`] would change it.
    pub fn meets(&self, map: &Brick) -> bool {
        let word = |n: Option<i32>| n.is_some_and(|n| COLOURS.iter().any(|c| c.1 == n));
        map.houses.iter().any(|h| word(h.tags.get(key::WALL_COLOUR)) || word(h.tags.get(key::ROOF_COLOUR)))
    }

    /// Gives each house whose colour is a word the word's shade, or takes the colour out where there is none: the
    /// house then has an ordinary one, as if the map had said nothing.
    pub fn lay(&self, map: &mut Brick) {
        for h in &mut map.houses {
            for (k, part) in [(key::WALL_COLOUR, 0), (key::ROOF_COLOUR, 1)] {
                let Some(n) = h.tags.get(k).filter(|n| COLOURS.iter().any(|c| c.1 == *n)) else { continue };
                match self.0.get(&n) {
                    Some(s) => h.tags.set(k, s[part]),
                    None => h.tags.unset(k),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_osm_format::Line;

    const FILE: &str = include_str!("../../../assets/houses/colours.ron");

    fn rgb(n: i32) -> [i32; 3] {
        [n >> 16 & 255, n >> 8 & 255, n & 255]
    }

    /// The walls' and the roofs' colours of a map whose houses say these, once the shades are laid on it.
    fn laid(shades: &Shades, says: &[(i32, i32)]) -> Vec<[Option<i32>; 2]> {
        let house = |&(wall, roof): &(i32, i32)| {
            let mut h = Line::default();
            h.tags.set(key::WALL_COLOUR, wall);
            h.tags.set(key::ROOF_COLOUR, roof);
            h
        };
        let mut map = Brick { houses: says.iter().map(house).collect(), ..Default::default() };
        shades.lay(&mut map);
        map.houses.iter().map(|h| [h.tags.get(key::WALL_COLOUR), h.tags.get(key::ROOF_COLOUR)]).collect()
    }

    /// Red is a red plaster under red tiles, figures stay, and without the file a word is as if it were not said.
    #[test]
    fn a_word_gets_its_shade_and_figures_stay() {
        let says = [(0xff0000, 0xff0000), (0xf2dfbb, 0x8d624f), (0xff0001, 0x808080)];
        let shades = Shades::read(FILE).unwrap();
        let (red, grey) = (shades.0[&0xff0000].map(Some), shades.0[&0x808080].map(Some));
        assert_eq!(laid(&shades, &says), [red, [Some(0xf2dfbb), Some(0x8d624f)], [Some(0xff0001), grey[1]]]);
        assert_eq!(laid(&Shades::default(), &says), [[None, None], [Some(0xf2dfbb), Some(0x8d624f)], [Some(0xff0001), None]]);
    }

    /// The rules the file gives for its shades: none is a screen's colour, each keeps the hue of its word, and a roof is
    /// darker than a wall, but for red.
    #[test]
    fn the_shades_keep_the_files_rules() {
        let shades = Shades::read(FILE).unwrap();
        for (word, said) in COLOURS {
            let [wall, roof] = shades.0[&said].map(rgb);
            for c in [wall, roof] {
                assert!(c.iter().all(|v| (30..=245).contains(v)) && c.iter().any(|v| *v >= 60), "{word}: {c:?} is a screen's colour");
            }
            assert!(roof.iter().sum::<i32>() < wall.iter().sum() || word == "red", "{word}: the roof is lighter than the wall");
            let pure = rgb(said);
            let most = *pure.iter().max().unwrap();
            let (strong, weak): (Vec<usize>, Vec<usize>) = (0..3).partition(|k| pure[*k] == most);
            assert!(weak.iter().all(|w| strong.iter().all(|s| wall[*w] < wall[*s])), "{word}: {wall:?} for {pure:?}");
        }
    }

    #[test]
    fn a_file_with_a_mistake_says_which() {
        let why = |from: &str, to: &str| {
            assert!(FILE.contains(from), "{from}");
            Shades::read(&FILE.replacen(from, to, 1)).unwrap_err()
        };
        assert_eq!(why("\"brown\"", "\"rosso\""), "\"rosso\" is no word for a colour that is read from the map");
        assert_eq!(why("\"lightgrey\"", "\"gray\""), "the colour \"grey\" is there twice");
        assert_eq!(why("(word: \"blue\"", "//"), "the word \"blue\" is missing");
        for (from, to) in [("\"red\", wall: (", "\"red\", wall: (9"), ("\"black\", wall:", "\"black\", wal:")] {
            let line = FILE[..FILE.find(from).unwrap()].lines().count();
            assert!(why(from, to).starts_with(&format!("{line}:")), "{}", why(from, to));
        }
    }
}
