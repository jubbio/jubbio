use super::{LineLayout, WrapBoundary};
use crate::{Pixels, px};
use std::ops::Range;

/// Where the glyphs of a line that contains right-to-left text are drawn.
///
/// `LineLayout::runs` keep the order of the text, so wrapping works the same for every script.
/// Each visual row is reordered here, after wrapping, as rule L2 of the Unicode bidirectional
/// algorithm asks. Lines without right-to-left text have no `Bidi` at all.
#[derive(Clone, Debug, Default)]
pub struct Bidi {
    /// Whether the paragraph itself reads from right to left.
    pub rtl: bool,
    /// One entry for every glyph, in the order of the runs.
    pub glyphs: Vec<BidiGlyph>,
}

/// The direction and horizontal metrics of one glyph.
#[derive(Clone, Copy, Debug)]
pub struct BidiGlyph {
    /// The embedding level. Odd levels read from right to left.
    pub level: u8,
    /// The pen movement of this glyph.
    pub advance: Pixels,
    /// The shift of this glyph in its reading direction.
    pub offset: Pixels,
    /// The byte index of this glyph in the text.
    pub index: usize,
    /// Trailing spaces of a row stay at the end of the paragraph's direction.
    pub space: bool,
}

/// One visual row. `left` holds the left edge of each glyph, relative to the row.
pub(crate) struct BidiRow<'a> {
    bidi: &'a Bidi,
    pub glyphs: Range<usize>,
    /// Glyphs from left to right.
    pub order: Vec<usize>,
    left: Vec<Pixels>,
    pub width: Pixels,
    /// The byte index following the row.
    end: usize,
}

impl Bidi {
    /// The first letter with a direction decides how a paragraph reads. `None`: no right-to-left letter at all.
    pub fn paragraph(text: &str) -> Option<bool> {
        if text.is_ascii() {
            return None;
        }
        let rtl = |c: char| {
            matches!(c as u32,
                0x05BE..=0x05F4 | 0x0608..=0x064A | 0x066D..=0x066F | 0x0671..=0x06D5 | 0x06E5..=0x06E6
                | 0x06EE..=0x06EF | 0x06FA..=0x08FF | 0x200F | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC
                | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)
                && c != '\u{060C}'
        };
        text.chars().any(rtl).then(|| {
            text.chars().find(|c| rtl(*c) || c.is_alphabetic()).is_some_and(rtl)
        })
    }

    fn row(&self, glyphs: Range<usize>, end: usize) -> BidiRow<'_> {
        let base = u8::from(self.rtl);
        let items = &self.glyphs[glyphs.clone()];
        let mut levels: Vec<u8> = items.iter().map(|glyph| glyph.level).collect();
        for (level, _) in levels.iter_mut().zip(items).rev().take_while(|(_, glyph)| glyph.space) {
            *level = base;
        }
        let mut order: Vec<usize> = (0..items.len()).collect();
        let highest = levels.iter().copied().max().unwrap_or(0);
        for level in (1..=highest).rev() {
            let mut start = 0;
            while start < order.len() {
                if levels[order[start]] < level {
                    start += 1;
                    continue;
                }
                let stop = (start..order.len())
                    .find(|ix| levels[order[*ix]] < level)
                    .unwrap_or(order.len());
                order[start..stop].reverse();
                start = stop;
            }
        }
        let mut left = vec![px(0.); items.len()];
        let mut width = px(0.);
        for item in &order {
            left[*item] = width;
            width += items[*item].advance;
        }
        order.iter_mut().for_each(|item| *item += glyphs.start);
        BidiRow { bidi: self, glyphs, order, left, width, end }
    }
}

impl BidiRow<'_> {
    pub fn left(&self, glyph: usize) -> Pixels {
        self.left[glyph - self.glyphs.start]
    }

    /// Where the glyph's outline starts.
    pub fn origin(&self, glyph: usize) -> Pixels {
        let item = &self.bidi.glyphs[glyph];
        let shift = if item.level % 2 == 1 { -item.offset } else { item.offset };
        self.left(glyph) + shift
    }

    /// The edge at which the character at `index` starts.
    pub fn x_for_index(&self, index: usize) -> Pixels {
        let edge = |glyph: usize, leading: bool| {
            let item = &self.bidi.glyphs[glyph];
            let right = (item.level % 2 == 1) == leading;
            self.left(glyph) + if right { item.advance } else { px(0.) }
        };
        if let Some(glyph) = self.glyphs.clone().find(|glyph| self.bidi.glyphs[*glyph].index >= index) {
            return edge(glyph, true);
        }
        self.glyphs.clone().next_back().map_or(px(0.), |glyph| edge(glyph, false))
    }

    fn next_index(&self, glyph: usize) -> usize {
        let index = self.bidi.glyphs[glyph].index;
        (glyph..self.glyphs.end)
            .map(|glyph| self.bidi.glyphs[glyph].index)
            .find(|next| *next > index)
            .unwrap_or(self.end)
    }

    /// The character under `x`, or the boundary nearest to it.
    pub fn index_for_x(&self, x: Pixels, closest: bool) -> usize {
        let under = self.order.iter().copied()
            .find(|glyph| x < self.left(*glyph) + self.bidi.glyphs[*glyph].advance);
        let Some(glyph) = under.or(self.order.last().copied()) else {
            return self.end;
        };
        let item = &self.bidi.glyphs[glyph];
        let right_half = x >= self.left(glyph) + item.advance / 2.;
        if closest && right_half != (item.level % 2 == 1) {
            self.next_index(glyph)
        } else {
            item.index
        }
    }

    /// The boundary at the left or the right end of the row.
    pub fn index_past(&self, right: bool) -> usize {
        if right == self.bidi.rtl {
            self.glyphs.clone().next().map_or(self.end, |glyph| self.bidi.glyphs[glyph].index)
        } else {
            self.end
        }
    }
}

impl LineLayout {
    /// The visual rows of a line that contains right-to-left text.
    pub(crate) fn bidi_rows(&self, boundaries: &[WrapBoundary]) -> Option<Vec<BidiRow<'_>>> {
        let bidi = self.bidi.as_deref()?;
        let mut run_start = 0;
        let starts: Vec<usize> = self.runs.iter().map(|run| {
            let start = run_start;
            run_start += run.glyphs.len();
            start
        }).collect();
        // A layout whose glyphs were changed afterwards is painted as it is.
        if run_start != bidi.glyphs.len() {
            return None;
        }
        let mut rows = Vec::with_capacity(boundaries.len() + 1);
        let mut start = 0;
        for boundary in boundaries {
            let next = starts[boundary.run_ix] + boundary.glyph_ix;
            rows.push(bidi.row(start..next, bidi.glyphs[next].index));
            start = next;
        }
        rows.push(bidi.row(start..run_start, self.len));
        Some(rows)
    }

    pub(crate) fn bidi_row(&self) -> Option<BidiRow<'_>> {
        self.bidi_rows(&[])?.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(rtl: bool, glyphs: &[(u8, bool)]) -> Bidi {
        Bidi {
            rtl,
            glyphs: glyphs.iter().enumerate().map(|(index, (level, space))| BidiGlyph {
                level: *level, advance: px(10.), offset: px(0.), index, space: *space,
            }).collect(),
        }
    }

    #[test]
    fn the_first_strong_letter_sets_the_direction() {
        assert_eq!(Bidi::paragraph("Ayarlar, ğüş 12"), None);
        assert_eq!(Bidi::paragraph("حسابات Jubbio"), Some(true));
        assert_eq!(Bidi::paragraph("18+ ولي الأمر"), Some(true));
        assert_eq!(Bidi::paragraph("Jubbio حساب"), Some(false));
        assert_eq!(Bidi::paragraph("，１２"), None);
    }

    #[test]
    fn right_to_left_words_start_at_the_right_edge() {
        let bidi = line(true, &[(1, false), (1, false), (1, false)]);
        let row = bidi.row(0..3, 3);
        assert_eq!(row.order, [2, 1, 0]);
        assert_eq!(row.x_for_index(0), px(30.));
        assert_eq!(row.x_for_index(3), px(0.));
        assert_eq!(row.index_for_x(px(29.), true), 0);
        assert_eq!(row.index_for_x(px(21.), true), 1);
        assert_eq!(row.index_for_x(px(21.), false), 0);
        assert_eq!((row.index_past(true), row.index_past(false)), (0, 3));
    }

    #[test]
    fn numbers_and_latin_words_keep_their_own_order() {
        // Two letters, "12", one letter, inside a right-to-left paragraph.
        let bidi = line(true, &[(1, false), (1, false), (2, false), (2, false), (1, false)]);
        assert_eq!(bidi.row(0..5, 5).order, [4, 2, 3, 1, 0]);
        // A right-to-left word inside a left-to-right sentence.
        let bidi = line(false, &[(0, false), (1, false), (1, false), (0, false)]);
        assert_eq!(bidi.row(0..4, 4).order, [0, 2, 1, 3]);
    }

    #[test]
    fn each_wrapped_row_is_ordered_alone_and_ends_with_its_space() {
        let bidi = line(true, &[(1, false), (1, true), (1, false), (1, false)]);
        let first = bidi.row(0..2, 2);
        assert_eq!((first.order.clone(), first.width), (vec![1, 0], px(20.)));
        let second = bidi.row(2..4, 4);
        assert_eq!(second.order, [3, 2]);
        assert_eq!(second.x_for_index(2), px(20.));
        let bidi = line(false, &[(1, false), (1, true)]);
        assert_eq!(bidi.row(0..2, 2).order, [0, 1]);
    }
}
