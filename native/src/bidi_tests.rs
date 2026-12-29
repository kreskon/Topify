//! Right-to-left text on the platform's own shaper: a line reads the right way round, wraps in
//! reading order, and left-to-right text is untouched, on Linux, Windows and macOS. GPUI does the
//! work; the three shapers hand glyphs over in different orders, so CI runs these on each.

use std::sync::Arc;

use gpui::{
    font, hsla, px, Pixels, PlatformTextSystem, ShapedLine, SharedString, TextRun, TextSystem,
    WindowTextSystem, WrappedLine,
};

/// A font each system has, and the CI runners. What it has no letters for falls back.
const FAMILY: &str = if cfg!(windows) {
    "Segoe UI"
} else if cfg!(target_os = "macos") {
    "Helvetica"
} else {
    "DejaVu Sans"
};
const SIZE: Pixels = px(16.);

const ARABIC: &str = "\u{639}\u{631}\u{628}\u{64a}";
const HEBREW: &str = "\u{5e2}\u{5d1}\u{5e8}\u{5d9}\u{5ea}";

struct Shaper {
    platform: Arc<dyn PlatformTextSystem>,
    window: WindowTextSystem,
}

impl Shaper {
    fn new() -> Self {
        // Not the platform's own: macOS makes one on the main thread only, which no test runs on,
        // and a headless one on Windows shapes nothing.
        #[cfg(target_os = "macos")]
        let platform: Arc<dyn PlatformTextSystem> = Arc::new(gpui_apple::AppleTextSystem::new());
        #[cfg(windows)]
        let platform = gpui_windows::text_system().unwrap();
        #[cfg(target_os = "linux")]
        let platform = gpui_platform::current_platform(true).text_system();
        let window = WindowTextSystem::new(Arc::new(TextSystem::new(platform.clone())));
        Shaper { platform, window }
    }

    fn run(text: &str) -> TextRun {
        TextRun {
            len: text.len(),
            font: font(FAMILY),
            color: hsla(0., 0., 0., 1.),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    fn line(&self, text: &str) -> ShapedLine {
        let text = SharedString::from(text.to_string());
        let run = Self::run(&text);
        self.window.shape_line(text, SIZE, &[run], None)
    }

    fn wrapped(&self, text: &str, width: Pixels, rows: Option<usize>) -> WrappedLine {
        let text = SharedString::from(text.to_string());
        let run = Self::run(&text);
        let mut lines = self.window.shape_text(text, SIZE, &[run], Some(width), rows).unwrap();
        assert_eq!(lines.len(), 1);
        lines.remove(0)
    }
}

/// The left edge of the glyph drawn for the character at `index`.
fn left(line: &ShapedLine, index: usize) -> Pixels {
    let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
    let of = glyphs.filter(|g| g.index == index).map(|g| g.position.x);
    of.reduce(Pixels::min).unwrap_or_else(|| panic!("no glyph for {index} of {}", line.text))
}

#[test]
fn left_to_right_text_stays_as_the_platform_shaped_it() {
    let shaper = Shaper::new();
    let font_id = shaper.window.resolve_font(&font(FAMILY));
    for text in [
        "The quick brown fox (Remix) [2026] feat. someone",
        "2026, 3:45, 100% (12)",
        "Beyonc\u{e9} \u{2013} D\u{e9}j\u{e0} Vu \u{b7} office ffi",
        "\u{41f}\u{435}\u{441}\u{43d}\u{44f} \u{3b1}\u{3b2}\u{3b3}",
        "\u{591c}\u{306b}\u{99c6}\u{3051}\u{308b} (Remix)",
        "e\u{301} \u{1f3b5} \u{1f469}\u{200d}\u{1f4bb} love",
    ] {
        assert!(!gpui::reads_right_to_left(text), "{text}");
        let run = gpui::FontRun { len: text.len(), font_id };
        let shaped = shaper.platform.layout_line(text, SIZE, &[run]);
        let line = shaper.line(text);
        assert_eq!(format!("{:?}", line.runs), format!("{:?}", shaped.runs), "{text}");
        assert_eq!(line.width(), shaped.width, "{text}");

        // Wrapped and cut short, the glyphs are the same ones, broken into rows.
        let long = [text; 8].join(" ");
        let whole = shaper.line(&long);
        for clamp in [None, Some(2)] {
            let wrapped = shaper.wrapped(&long, px(150.), clamp);
            let line = &wrapped.unwrapped_layout;
            assert_eq!(format!("{:?}", line.runs), format!("{:?}", whole.runs), "{text}");
            assert!(!wrapped.wrap_boundaries.is_empty(), "{text}");
        }
    }
}

#[test]
fn a_line_reads_in_the_direction_of_its_first_letter() {
    let shaper = Shaper::new();
    for word in [ARABIC, HEBREW] {
        let last = word.char_indices().last().unwrap().0;
        // Opens in Arabic: it reads from the right, the Latin word and the number still to the
        // right in themselves. Which side of the word its brackets and the number go to is the
        // platform's: DirectWrite keeps them in the word's direction.
        let line = shaper.line(&format!("{word} (Remix) 2026"));
        let at = |c| left(&line, line.text.find(c).unwrap());
        assert!(gpui::reads_right_to_left(&line.text));
        assert!(left(&line, 0) > left(&line, last));
        assert!(left(&line, last) > at('x') && at('x') > at('R'));
        assert!(left(&line, last) > at('6') && at('6') > at('2'));

        // Opens in Latin: from the left, the Arabic word to the left in itself.
        let line = shaper.line(&format!("Remix {word} end"));
        let at = |c| left(&line, line.text.find(c).unwrap());
        assert!(!gpui::reads_right_to_left(&line.text));
        assert!(at('R') < at('x') && at('x') < left(&line, 6 + last));
        assert!(left(&line, 6 + last) < left(&line, 6) && left(&line, 6) < at('n'));
        // A number after it goes on in its direction.
        let line = shaper.line(&format!("Remix {word} 2026"));
        let at = |c| left(&line, line.text.find(c).unwrap());
        assert!(at('x') < at('2') && at('2') < at('6') && at('6') < left(&line, 6 + last));

        // A number says nothing about the direction, so it opens the line on the right.
        let line = shaper.line(&format!("2026 {word}!"));
        let at = |c| left(&line, line.text.find(c).unwrap());
        assert!(gpui::reads_right_to_left(&line.text));
        assert!(at('6') > at('2') && at('2') > left(&line, 5));
        assert!(left(&line, 5) > left(&line, 5 + last) && left(&line, 5 + last) > at('!'));
    }
}

#[test]
fn every_character_has_its_glyph_on_the_line() {
    let shaper = Shaper::new();
    for text in [
        format!("{ARABIC} (Remix) 2026"),
        format!("2026 {ARABIC}"),
        format!("100% {HEBREW}"),
        format!("{HEBREW} - {ARABIC} feat. X"),
    ] {
        let line = shaper.line(&text);
        let glyphs: Vec<_> = line.runs.iter().flat_map(|run| run.glyphs.iter()).collect();
        // Give or take a dot that hangs over its letter.
        let room = px(-2.)..line.width() + px(2.);
        assert!(glyphs.iter().all(|g| room.contains(&g.position.x)), "{text} {glyphs:?}");
        for (ix, c) in text.char_indices() {
            // A font may draw two joined letters as one glyph.
            let joins = ('\u{600}'..'\u{700}').contains(&c);
            assert!(joins || glyphs.iter().any(|g| g.index == ix), "{text} {ix} {glyphs:?}");
        }
        assert!(glyphs.iter().all(|g| text.is_char_boundary(g.index)), "{text} {glyphs:?}");
    }
}

#[test]
fn wrapped_rows_follow_the_text() {
    let shaper = Shaper::new();
    let width = px(200.);
    for text in [
        format!("{ARABIC} {HEBREW} ").repeat(20),
        format!("Hello {ARABIC} 2026 ").repeat(20),
        format!("{HEBREW} (Remix) ").repeat(20),
    ] {
        let line = shaper.wrapped(text.trim_end(), width, None);
        let layout = &line.unwrapped_layout;
        assert!(line.wrap_boundaries.len() > 5, "{text} {}", line.wrap_boundaries.len());
        // Every row is as wide as its room at most.
        let at = |wrap: &gpui::WrapBoundary| &layout.runs[wrap.run_ix].glyphs[wrap.glyph_ix];
        let starts: Vec<_> = std::iter::once(px(0.))
            .chain(line.wrap_boundaries.iter().map(|wrap| at(wrap).position.x))
            .chain([layout.width])
            .collect();
        assert!(starts.windows(2).all(|row| row[1] - row[0] <= width + px(0.5)), "{starts:?}");
        // The text goes on from row to row: all of one stands before all of the next.
        let mut rows = vec![Vec::new()];
        for (run_ix, run) in layout.runs.iter().enumerate() {
            for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                let opens = |w: &gpui::WrapBoundary| (w.run_ix, w.glyph_ix) == (run_ix, glyph_ix);
                if line.wrap_boundaries.iter().any(opens) {
                    rows.push(Vec::new());
                }
                rows.last_mut().unwrap().push(glyph.index);
            }
        }
        for pair in rows.windows(2) {
            assert!(pair[0].iter().max() < pair[1].iter().min(), "{text} {pair:?}");
        }
    }
}

/// The mark `i18n::init` puts before an Arabic string that opens with a Latin word: it turns the
/// line around and takes no room, whatever font the system finds it in.
#[test]
fn a_right_to_left_mark_turns_the_line_and_draws_nothing() {
    let shaper = Shaper::new();
    let text = format!("Last.fm {ARABIC}.");
    let marked = shaper.line(&format!("\u{200f}{text}"));
    let plain = shaper.line(&text);
    assert!(!gpui::reads_right_to_left(&plain.text) && gpui::reads_right_to_left(&marked.text));
    assert!((marked.width() - plain.width()).abs() < px(0.5), "{:?}", marked.width());
    let at = |line: &ShapedLine, c| left(line, line.text.find(c).unwrap());
    assert!(at(&marked, "Last") > at(&marked, ARABIC), "the Latin word comes first, on the right");
    assert!(at(&marked, ".fm") > at(&marked, "Last"), "and still reads to the right in itself");
    assert_eq!(left(&marked, marked.text.len() - 1), px(0.), "the full stop ends the line");
}
