//! The big photograph behind a search's top result, and a picture painted to fill its box.

use super::super::widgets::zoomed;
use super::*;
use gpui::Bounds;

/// `art` filling its box as `object-fit: cover` does, grown by `zoom` about its middle, inside the
/// box's rounded corners.
pub(in crate::ui) fn layer(
    art: Arc<RenderImage>,
    corners: impl Into<Corners<Pixels>>,
    zoom: f32,
) -> gpui::Canvas<()> {
    let corners = corners.into();
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, _, window, _| {
            let grown = zoomed(b, art.size(0), zoom);
            let _ = window.paint_image(b, grown, corners, art.clone(), 0, false);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
