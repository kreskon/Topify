//! The Recap's share card: a 1080 by 1920 story image, written as an SVG and drawn with resvg.
//! Topify's own look, the same for everyone whatever their theme: the picture leaves the app.

use std::fmt::Write as _;
use std::sync::Arc;

use resvg::usvg::{self, fontdb};
use resvg::{tiny_skia, usvg::Transform};

use crate::theme;

const W: u32 = 1080;
const H: u32 = 1920;
const PAD: f32 = 88.;
const PINK: &str = "#FF54A5";
const INK: &str = "#0D0B14";
const CREAM: &str = "#FFF6EA";
const FACE: &str = "Onest";
const MARK: &str = include_str!("../../../../assets/icons/LogoMark.svg");
const WORDMARK: &[u8] = include_bytes!("../../../../assets/fonts/Syne-800.ttf");

pub struct Card {
    /// "Recap 2026".
    pub heading: String,
    pub minutes: String,
    pub minutes_label: String,
    pub song_label: String,
    pub title: String,
    pub artist: String,
    /// The cover as the network or the disk had it.
    pub cover: Option<Vec<u8>>,
    pub columns: [(String, Vec<String>); 2],
    /// The listener type.
    pub badge: String,
}

/// How wide `text` is at `size` in the card's face. A glyph the face lacks counts as wide.
fn width(face: &ttf_parser::Face, text: &str, size: f32) -> f32 {
    let em = f32::from(face.units_per_em());
    let one = |c: char| {
        let glyph = face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g));
        glyph.map_or(1., |a| f32::from(a) / em)
    };
    text.chars().map(one).sum::<f32>() * size
}

/// `text` cut to `max` px with an ellipsis.
fn fit(face: &ttf_parser::Face, text: &str, size: f32, max: f32) -> String {
    if width(face, text, size) <= max {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| format!("{}…", chars[..n].iter().collect::<String>().trim_end());
    let n = (0..chars.len()).rev().find(|n| width(face, &cut(*n), size) <= max).unwrap_or(0);
    cut(n)
}

fn escape(s: &str) -> String {
    s.chars()
        // XML has no way to write a control character.
        .filter(|c| !c.is_control())
        .fold(String::new(), |mut out, c| {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                c => out.push(c),
            }
            out
        })
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            let at = (n >> (18 - 6 * i) & 63) as usize;
            out.push(if i <= c.len() { char::from(ABC[at]) } else { '=' });
        }
    }
    out
}

/// The cover cropped to a square and written as a PNG, whatever it came as. None when it does not
/// decode.
fn square(bytes: &[u8]) -> Option<Vec<u8>> {
    let pic = image::load_from_memory(bytes).ok()?;
    let side = pic.width().min(pic.height());
    let (x, y) = ((pic.width() - side) / 2, (pic.height() - side) / 2);
    png(&pic.crop_imm(x, y, side, side).to_rgba8())
}

fn png(pic: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    pic.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// The mark in `colour`, `size` wide at `x`, `y`.
fn mark(x: f32, y: f32, size: f32, colour: &str) -> String {
    let path = MARK.split("d=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or_default();
    let k = size / 270.;
    format!(r#"<path transform="translate({x} {y}) scale({k})" fill="{colour}" d="{path}"/>"#)
}

/// A starburst centred on (`x`, `y`).
fn burst(x: f32, y: f32, r: f32) -> String {
    let points = super::star(14, 0.8)
        .map(|(px, py)| format!("{:.1},{:.1}", x + px * r, y + py * r))
        .collect::<Vec<_>>()
        .join(" ");
    format!(r#"<polygon fill="{INK}" points="{points}"/>"#)
}

/// The card as an SVG.
fn svg(d: &Card, face: &ttf_parser::Face) -> String {
    let (w, h) = (W as f32, H as f32);
    let mid = w / 2.;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{W}" height="{H}" viewBox="0 0 {W} {H}" font-family="{FACE}" font-weight="700"><rect width="{W}" height="{H}" fill="{PINK}"/>"#
    );
    // Dots that shrink away from two corners, the slides' halftone.
    for (cx, cy, reach) in [(w, 0., 820.), (0., h, 720.)] {
        for iy in 0..(H / 30) {
            for ix in 0..(W / 30) {
                let (x, y) = (14. + ix as f32 * 30., 14. + iy as f32 * 30.);
                let r = 5.5 * (1. - (x - cx).hypot(y - cy) / reach);
                if r >= 0.6 {
                    let _ = write!(
                        out,
                        r#"<circle cx="{x}" cy="{y}" r="{r:.1}" fill="{INK}" fill-opacity="0.14"/>"#
                    );
                }
            }
        }
    }
    let mut text = |x: f32, y: f32, size: f32, anchor: &str, fill: &str, max: f32, s: &str| {
        let s = escape(&fit(face, s, size, max));
        let _ = write!(
            out,
            r#"<text x="{x}" y="{y}" font-size="{size}" text-anchor="{anchor}" fill="{fill}">{s}</text>"#
        );
    };
    let full = w - 2. * PAD;
    text(w - PAD, 150., 34., "end", INK, 420., &d.heading);
    text(mid, 985., 30., "middle", INK, full, &d.song_label);
    text(mid, 1062., 70., "middle", INK, full, &d.title);
    text(mid, 1116., 40., "middle", INK, full, &d.artist);
    for (i, (label, rows)) in d.columns.iter().enumerate() {
        let x = if i == 0 { PAD } else { mid + 30. };
        let room = mid - PAD - 30.;
        text(x, 1468., 30., "start", INK, room, label);
        for (n, row) in rows.iter().take(5).enumerate() {
            let y = 1530. + n as f32 * 60.;
            text(x, y, 36., "start", CREAM, 50., &(n + 1).to_string());
            text(x + 50., y, 36., "start", INK, room - 50., row);
        }
    }
    text(w - PAD, h - 66., 36., "end", INK, 520., &d.badge);
    // The minutes on an ink band.
    let _ = write!(
        out,
        r#"<rect x="{PAD}" y="1160" width="{full}" height="236" rx="44" fill="{INK}"/><text x="{mid}" y="1306" font-size="140" text-anchor="middle" fill="{PINK}">{}</text><text x="{mid}" y="1362" font-size="36" text-anchor="middle" fill="{CREAM}">{}</text>"#,
        escape(&d.minutes),
        escape(&fit(face, &d.minutes_label, 36., full - 80.)),
    );
    out.push_str(&mark(PAD, 98., 72., INK));
    let _ = write!(
        out,
        r#"<text x="{}" y="152" font-family="Syne" font-weight="800" font-size="54" fill="{INK}">Topify</text><text x="{PAD}" y="{}" font-size="36" fill="{INK}">topify.kreskon.com</text>"#,
        PAD + 92.,
        h - 66.,
    );
    // The song of the year as a polaroid, tilted, with its #1.
    let (pw, edge) = (600., 28.);
    let (x, y, side) = ((w - pw) / 2., 236., pw - 2. * edge);
    let ph = edge + side + 92.;
    let _ = write!(
        out,
        r#"<g transform="rotate(-3 {mid} {})"><rect x="{x}" y="{y}" width="{pw}" height="{ph}" fill="{INK}" fill-opacity="0.18" transform="translate(10 18)"/><rect x="{x}" y="{y}" width="{pw}" height="{ph}" fill="white"/>"#,
        y + ph / 2.
    );
    let (ix, iy) = (x + edge, y + edge);
    match d.cover.as_deref().and_then(square) {
        Some(pic) => {
            let _ = write!(
                out,
                r#"<image x="{ix}" y="{iy}" width="{side}" height="{side}" xlink:href="data:image/png;base64,{}"/>"#,
                base64(&pic)
            );
        }
        None => {
            let _ = write!(
                out,
                r#"<rect x="{ix}" y="{iy}" width="{side}" height="{side}" fill="{INK}"/>{}"#,
                mark(ix + side * 0.3, iy + side * 0.3, side * 0.4, PINK)
            );
        }
    }
    let _ = write!(
        out,
        r#"</g>{}<text x="{}" y="{}" font-size="72" text-anchor="middle" fill="{PINK}">#1</text></svg>"#,
        burst(x + 24., y + 34., 96.),
        x + 24.,
        y + 60.
    );
    out
}

/// The card as PNG bytes.
pub fn draw(d: &Card) -> Result<Vec<u8>, String> {
    let bytes = theme::bold_face(FACE).ok_or("the card's face is not bundled")?;
    let face = ttf_parser::Face::parse(bytes, 0).map_err(|e| e.to_string())?;
    let mut db = fontdb::Database::new();
    // For the scripts the bundled faces have no glyphs for.
    db.load_system_fonts();
    db.load_font_data(bytes.to_vec());
    db.load_font_data(WORDMARK.to_vec());
    let opts = usvg::Options { fontdb: Arc::new(db), ..Default::default() };
    let tree = usvg::Tree::from_str(&svg(d, &face), &opts).map_err(|e| e.to_string())?;
    let mut map = tiny_skia::Pixmap::new(W, H).ok_or("no room for the card")?;
    resvg::render(&tree, Transform::default(), &mut map.as_mut());
    // Every pixel is opaque (the field fills the card), so premultiplied is plain.
    let pic = image::RgbaImage::from_raw(W, H, map.take()).ok_or("the card came out short")?;
    png(&pic).ok_or_else(|| "the card does not encode".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_draws_whatever_the_names_hold() {
        let card = Card {
            heading: "Recap 2026".into(),
            minutes: "18 572".into(),
            minutes_label: "минут".into(),
            song_label: "Песня года".into(),
            title: "<Rock & \"Roll\"> ".repeat(12),
            artist: "Кино\u{1}".into(),
            cover: Some(b"not a picture".to_vec()),
            columns: [("A".into(), vec!["x".into(); 8]), ("B".into(), Vec::new())],
            badge: "Explorer".into(),
        };
        let png = draw(&card).unwrap();
        let pic = image::load_from_memory(&png).unwrap();
        assert_eq!((pic.width(), pic.height()), (W, H));
        assert_eq!(pic.to_rgba8().get_pixel(540, 1930 - 20).0, [0xFF, 0x54, 0xA5, 255]);
    }

    #[test]
    fn base64_pads() {
        assert_eq!([b"a".as_slice(), b"ab", b"abc"].map(base64), ["YQ==", "YWI=", "YWJj"]);
    }
}
