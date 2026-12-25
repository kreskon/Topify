//! The big photograph behind a search's top result, and a picture painted to fill its box.

use super::super::widgets::zoomed;
use super::*;
use gpui::Bounds;

/// `item`'s picture for a large card: the photograph at `photo`, or, without one or once it has
/// failed, the item's own cover. `None` while it loads. Read in the render that draws it (D51).
pub(in crate::ui) fn picture_of(
    item: &BrowseItem,
    photo: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let net = |url: &str| super::super::covers::net(wide(url, 1080));
    // A playlist's own cover is a file on this disk.
    let cover = match item.thumbnail.as_deref() {
        Some(url) if url.starts_with("http") => Some(net(url)),
        _ => {
            let song = SongItem { thumbnail: item.thumbnail.clone(), ..Default::default() };
            super::super::widgets::cover_src(&song, 1080)
        }
    };
    for src in [photo.map(net), cover].into_iter().flatten() {
        match motion::resolve(&Some(src), window, cx) {
            Some(Some(art)) => return Some(art),
            None => return None,
            Some(None) => {}
        }
    }
    None
}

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

/// A banner's address at `w` px wide, its shape kept: `thumb` makes a square of what it sizes. A
/// video's still comes cut to 400 px by its query, and whole without one.
fn wide(url: &str, w: u32) -> String {
    if let Some((still, _)) = url.split_once('?').filter(|_| url.contains("i.ytimg.com")) {
        return still.to_owned();
    }
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let Some(at) = url.find("=w") else { return url.to_owned() };
    let rest = &url[at + 2..];
    let n = digits(rest);
    let Some(tail) = rest[n..].strip_prefix("-h") else { return url.to_owned() };
    let m = digits(tail);
    match (rest[..n].parse::<f32>(), tail[..m].parse::<f32>()) {
        (Ok(w0), Ok(h0)) if w0 > 0. => {
            let h = (w as f32 * h0 / w0).round();
            format!("{}=w{w}-h{h}{}", &url[..at], &tail[m..])
        }
        _ => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::wide;

    #[test]
    fn a_banner_keeps_its_shape_at_any_width() {
        assert_eq!(
            wide("https://lh3.x/a=w2880-h1200-p-l90-rj", 1080),
            "https://lh3.x/a=w1080-h450-p-l90-rj"
        );
        assert_eq!(wide("https://yt3.x/a=s88-c-k", 1080), "https://yt3.x/a=s88-c-k");
        assert_eq!(
            wide("https://i.ytimg.com/vi/x/hq.jpg?sqp=-oay&rs=AM", 1080),
            "https://i.ytimg.com/vi/x/hq.jpg"
        );
    }
}
