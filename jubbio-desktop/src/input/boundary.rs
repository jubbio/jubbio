//! Pointer events can refer to the previous frame's glyphs after an edit. Never slice the new
//! UTF-8 text with an offset that belonged to that old layout.
pub(super) fn clamp(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_ascii_glyph_offsets_are_safe_after_an_emoji_replaces_the_text() {
        for index in 0..4 {
            assert_eq!(clamp("😀", index), 0);
        }
        assert_eq!(clamp("😀", 4), 4);
    }
    #[test]
    fn stale_offsets_past_a_shorter_edit_clamp_to_the_end() {
        assert_eq!(clamp("ş", usize::MAX), 2);
        assert_eq!(clamp("", 10), 0);
    }
    #[test]
    fn valid_unicode_boundaries_are_preserved() {
        for (index, _) in "aş😀z".char_indices() {
            assert_eq!(clamp("aş😀z", index), index);
        }
    }
}
