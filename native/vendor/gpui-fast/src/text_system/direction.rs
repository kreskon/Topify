//! TOPIFY: which way a text reads, for the app to set it against the right edge.

/// Whether `text` is a right-to-left paragraph: its first strong letter is Arabic, Hebrew or the
/// like. Text without a strong letter reads left to right.
pub fn reads_right_to_left(text: &str) -> bool {
    !text.is_ascii() && unicode_bidi::get_base_direction(text) == unicode_bidi::Direction::Rtl
}
