//! The window's frame: the title bar over a row of plates (the library, the page, what plays) over
//! the player bar, a gap between each two, all on one ground ([`super::backdrop`]). Every page
//! sizes itself from the window, so the plates' widths are worked out here and nowhere else.

use gpui::{canvas, point, prelude::*, px, App, Hsla, IntoElement, Pixels, Window};
use gpui_component::ActiveTheme as _;

use super::{backdrop, nav::Ui, sidebar, Panels};

/// The title bar's height, and the player bar's.
/// The window's buttons are squares of it (`WindowControls` in the kit's `title_bar.rs`).
pub(super) const TOP_H: f32 = 40.;
pub(super) const FOOT_H: f32 = 80.;
/// Between two plates, and between a plate and the window's edge.
pub(super) const GAP: f32 = 8.;
/// The plate at the right.
pub(super) const PANEL_W: f32 = 328.;
/// The window from which that plate stands beside the page; narrower, it lies over it.
pub(super) const DOCK: f32 = 1140.;
/// What a page leaves under its last row.
pub(super) const PAGE_END: f32 = 24.;

/// What the plate at the right shows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Side {
    Now,
    Queue,
    Lyrics,
}

pub(super) fn docks(w: f32) -> bool {
    w >= DOCK
}

/// The plate at the right in a window `w` wide. What plays only shows where it stands beside the
/// page: lying over it, it would hide what the listener came for.
pub(super) fn side(p: &Panels, playing: bool, w: f32) -> Option<Side> {
    if p.show_queue() {
        Some(Side::Queue)
    } else if p.show_lyrics() && !p.big {
        Some(Side::Lyrics)
    } else {
        (p.side && playing && !p.player && docks(w)).then_some(Side::Now)
    }
}

/// What the plate at the right takes of the page's width, its gap included.
pub(super) fn side_w(window: &Window, cx: &App) -> f32 {
    let ui = cx.global::<Ui>();
    let w = f32::from(crate::ui::page_size(window).width);
    let playing = ui.playback.read(cx).now.is_some();
    match side(ui.panels.read(cx), playing, w) {
        Some(_) if docks(w) => PANEL_W + GAP,
        _ => 0.,
    }
}

/// The page's plate.
pub(super) fn page_width(window: &Window, cx: &App) -> f32 {
    let w = f32::from(crate::ui::page_size(window).width);
    w - sidebar::width_in(w) - GAP - side_w(window, cx)
}

/// The plates' corners.
pub(super) fn radius(cx: &App) -> Pixels {
    if crate::theme::extra(cx).material {
        px(24.)
    } else {
        crate::theme::radius_xl()
    }
}

/// A plate's fill: over the cover's light it lets some of it through.
pub(super) fn plate(cx: &App) -> Hsla {
    let bg = cx.theme().background;
    match backdrop::lit() {
        true if cx.theme().is_dark() => bg.opacity(0.5),
        true => bg.opacity(0.6),
        false => bg,
    }
}

pub(super) fn hairline(cx: &App) -> Hsla {
    cx.theme().foreground.opacity(if cx.theme().is_dark() { 0.07 } else { 0.09 })
}

/// The plate's four corners cut round in the ground's own colour, over whatever the page paints
/// into them (a header's wash, Home's light): GPUI's rounding clips no children.
pub(super) fn corners(cx: &App) -> impl IntoElement {
    let r = radius(cx);
    canvas(
        |_, _, _| {},
        move |b, _, window, cx| {
            // A corner at `c`; `x` and `y` point into the plate.
            for (c, x, y) in [
                (b.origin, 1., 1.),
                (b.top_right(), -1., 1.),
                (b.bottom_left(), 1., -1.),
                (b.bottom_right(), -1., -1.),
            ] {
                let mut path = gpui::PathBuilder::fill();
                path.move_to(c);
                path.line_to(point(c.x + r * x, c.y));
                // Round the plate's corner: the way there turns by which corner it is.
                path.arc_to(point(r, r), px(0.), false, x != y, point(c.x, c.y + r * y));
                path.close();
                if let Ok(path) = path.build() {
                    let at = point(c.x + r * (0.15 * x), c.y + r * (0.15 * y));
                    window.paint_path(path, backdrop::at(at, window, cx));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_plate_shows_one_thing_and_what_plays_only_beside_the_page() {
        let mut p = Panels::default();
        assert_eq!(side(&p, false, 1400.), None, "nothing plays");
        assert_eq!(side(&p, true, 1400.), Some(Side::Now));
        assert_eq!(side(&p, true, 900.), None, "no room beside the page");
        p.toggle_queue();
        assert_eq!(side(&p, true, 900.), Some(Side::Queue));
        p.lyrics = true;
        p.big = true;
        assert_eq!(side(&p, true, 1400.), Some(Side::Queue), "enlarged lyrics are the page's");
    }
}
