//! Search under an empty field: the recent searches as a few lines of pills, each with the picture
//! of what it found, then Moods & Genres as tiles: the name on the colour of a cover from inside the
//! category, that cover in the tile's corner.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Corners, Div, ElementId, FontWeight, Hsla,
    MouseButton, RenderImage, Rgba, SharedString, Window,
};
use gpui_component::skeleton::Skeleton;
use gpui_component::{ActiveTheme as _, StyledExt as _};
use innertube::models::browse::Mood;
use innertube::{BrowseItem, SongItem};

use super::super::hover::{self, Draw, Look};
use super::super::nav::{self, fetch, Page};
use super::super::widgets::{cover, icon};
use super::super::{cards, covers, motion};
use super::{Host as _, SearchPage};
use crate::i18n::{t, tf};
use crate::theme;

/// Where a search started from the field is kept, newest first (`personal.searches` in the web
/// UI, which keeps it in the webview's storage, out of reach here).
const RECENT_KEY: &str = "native_recent_searches";
/// What each of them found first, by the search in lower case.
const FACES_KEY: &str = "native_recent_faces";
const MAX_RECENT: usize = 12;
/// What each category's poster shows and when it was fetched ([`Art`]), by its `params`.
const ART_KEY: &str = "native_mood_art";
/// A category's first playlists change over weeks: they are fetched again after one.
const ART_TTL: u64 = 7 * 24 * 3600;
/// The browse id every Moods & Genres tile opens with its own `params`.
const MOODS_CATEGORY: &str = "FEmusic_moods_and_genres_category";

/// What a category's poster shows: the covers of its first playlists, a few of their names, and when
/// they were read.
pub(super) type Art = (Vec<String>, Vec<String>, u64);
const COVERS: usize = 3;
const NAMES: usize = 4;

/// The gap between posters (`gap-4`).
const GAP: f32 = 16.;
/// A pill, and the picture at its left.
pub(super) const PILL_H: f32 = 34.;
const PILL_ART: f32 = 26.;

/// The narrowest a tile gets, its height for its width, and its cover's side for its height.
const TILE_W: f32 = 196.;
const TILE_RATIO: f32 = 0.56;
const TILE_ART: f32 = 0.68;

/// How many of `n` posters, `min` wide or more, go across `width`, and how wide each is. One more or
/// one fewer than fits best is taken when it leaves fewer holes in the last row: six posters with
/// room for five would leave one of them alone under the rest. Never one a row where two fit.
fn tile_grid(min: f32, width: f32, n: usize) -> (usize, f32) {
    let fits = (((width + GAP) / (min + GAP)).floor() as usize).max(1);
    let w = |cols: usize| ((width - GAP * (cols - 1) as f32) / cols as f32).floor();
    let holes = |cols: usize| (cols - n % cols) % cols;
    let near = [fits, fits + 1, fits - 1];
    let cols = near
        .into_iter()
        .filter(|c| n > fits && *c > 1 && w(*c) >= 0.85 * min)
        .min_by_key(|c| holes(*c))
        .unwrap_or(fits);
    (cols, w(cols))
}

/// The searches made here, newest first, and what each found first.
pub(super) struct Recents {
    list: Vec<String>,
    faces: HashMap<String, BrowseItem>,
}

impl Recents {
    pub(super) fn load(db: &topify_core::db::Db) -> Recents {
        let list = db.get_setting(RECENT_KEY).and_then(|v| serde_json::from_str(&v).ok());
        let mut list: Vec<String> = list.unwrap_or_default();
        list.retain(|q| !is_link(q));
        let faces = db.get_setting(FACES_KEY).and_then(|v| serde_json::from_str(&v).ok());
        Recents { list, faces: faces.unwrap_or_default() }
    }

    /// `query` to the front, its runs of spaces collapsed, an earlier copy in any case dropped, at
    /// most [`MAX_RECENT`], and with `face` what it found. False for a blank one, and for a link: it
    /// was opened, not searched for.
    fn note(&mut self, query: &str, face: Option<&BrowseItem>) -> bool {
        let q = query.split_whitespace().collect::<Vec<_>>().join(" ");
        if q.is_empty() || is_link(&q) {
            return false;
        }
        let key = q.to_lowercase();
        self.list.retain(|s| s.to_lowercase() != key);
        self.list.insert(0, q);
        self.list.truncate(MAX_RECENT);
        if let Some(face) = face {
            self.faces.insert(key, face.clone());
        }
        self.prune();
        true
    }

    /// Only the searches still listed keep a picture.
    fn prune(&mut self) {
        let list: Vec<String> = self.list.iter().map(|q| q.to_lowercase()).collect();
        self.faces.retain(|q, _| list.contains(q));
    }

    fn save(&self, db: &topify_core::db::Db) {
        db.set_setting(RECENT_KEY, &serde_json::to_string(&self.list).unwrap_or_default());
        db.set_setting(FACES_KEY, &serde_json::to_string(&self.faces).unwrap_or_default());
    }

    pub(super) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

fn is_link(query: &str) -> bool {
    query.starts_with("https://") || query.starts_with("http://")
}

impl SearchPage {
    /// A search made, or something opened from its suggestions, with what it found when known.
    pub(super) fn note_recent(&mut self, query: &str, face: Option<&BrowseItem>) {
        if self.recents.note(query, face) {
            self.recents.save(&self.state.db);
        }
    }

    fn forget(&mut self, query: &str, cx: &mut Context<Self>) {
        self.recents.list.retain(|q| q != query);
        self.recents.prune();
        self.recents.save(&self.state.db);
        self.layout();
        cx.notify();
    }

    fn clear_recent(&mut self, cx: &mut Context<Self>) {
        self.recents.list.clear();
        self.recents.prune();
        self.recents.save(&self.state.db);
        self.layout();
        cx.notify();
    }

    /// The recent searches: their heading, the button that clears them, and two lines of pills.
    pub(super) fn recent_row(&self, cx: &mut Context<Self>) -> Div {
        let (muted, fg) = (cx.theme().muted_foreground, cx.theme().foreground);
        let clear = div()
            .id("recent-clear")
            .flex_none()
            .cursor_pointer()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(muted)
            .hover(move |s| s.text_color(fg))
            .on_click(cx.listener(|this, _, _, cx| this.clear_recent(cx)))
            .child(t("search.clear_recent"));
        let head = cards::heading(t("search.recent"), None, cx)
            .child(div().flex_1().min_w_6())
            .child(clear);
        let pills = self.recents.list.iter().enumerate().map(|(i, q)| {
            let face = self.recents.faces.get(&q.to_lowercase());
            let id: ElementId = ("recent", i).into();
            let (copy, copied) = (q.clone(), face.cloned());
            let draw: Draw = Rc::new(move |look, _, cx| {
                recent_pill(&copy, copied.as_ref(), look.t, true, cx).into_any_element()
            });
            let (again, gone) = (q.clone(), q.clone());
            let forget = tf("search.forget", &[("query", q)]);
            let el = recent_pill(q, face, 0., false, cx)
                .id(id.clone())
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.take_query(again.clone(), window, cx)
                }))
                // Over the X its face draws.
                .child(
                    div()
                        .id(("recent-forget", i))
                        .cursor_pointer()
                        .absolute()
                        .right_0()
                        .top_0()
                        .size(px(PILL_H))
                        .rounded_full()
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(forget.clone()).build(window, cx)
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.forget(&gone, cx)
                        })),
                );
            hover::report(el, id, draw)
        });
        let pills = pills.collect::<Vec<_>>();
        div().pt_2().child(head).child(
            // What a third line would hold is left out whole.
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .max_h(px(2. * PILL_H + 8.))
                .overflow_hidden()
                .children(pills),
        )
    }

    /// Moods & Genres, asked for once the page shows with nothing searched. A failure leaves no
    /// tiles; the recent searches still show.
    pub(super) fn load_moods(&mut self, cx: &mut Context<Self>) {
        self.moods_asked = true;
        let st = self.state.clone();
        let job = async move {
            let client = st.clients.get(innertube::METADATA_CLIENT)?;
            st.it.moods(client).await.ok()
        };
        fetch(cx, job, |this, got, cx| {
            this.moods = Some(got.unwrap_or_default());
            this.layout();
            this.load_art(0, cx);
            cx.notify();
        });
    }

    /// The covers and names for section `sec`'s posters that have none or stale ones, then the next
    /// section's, so the ones on screen land first. YouTube draws a category without art: these are
    /// its first playlists', six categories asked at a time. One that fails keeps its tint.
    fn load_art(&mut self, sec: usize, cx: &mut Context<Self>) {
        let now = topify_core::db::now_secs() as u64;
        let Some(section) = self.moods.as_ref().and_then(|m| m.get(sec)) else {
            // Done: whatever YouTube no longer lists ages out of the store.
            self.art.retain(|_, (_, _, at)| now.saturating_sub(*at) <= ART_TTL);
            let v = serde_json::to_string(&self.art).unwrap_or_default();
            self.state.db.set_setting(ART_KEY, &v);
            return;
        };
        let due: Vec<String> = section
            .items
            .iter()
            .map(|m| m.params.clone())
            .filter(|p| self.art.get(p).is_none_or(|(_, _, at)| now.saturating_sub(*at) > ART_TTL))
            .collect();
        if due.is_empty() {
            return self.load_art(sec + 1, cx);
        }
        let st = self.state.clone();
        let job = async move {
            let mut got = Vec::new();
            for chunk in due.chunks(6) {
                let mut set = tokio::task::JoinSet::new();
                for p in chunk.iter().cloned() {
                    let st = st.clone();
                    set.spawn(async move {
                        let client = st.clients.get(innertube::METADATA_CLIENT)?;
                        let items =
                            st.it.browse_grid(client, MOODS_CATEGORY, Some(&p)).await.ok()?;
                        let names = items.iter().take(NAMES).map(|i| i.title.clone()).collect();
                        let mut covers: Vec<String> = Vec::new();
                        for url in items.into_iter().filter_map(|i| i.thumbnail) {
                            if covers.len() < COVERS && !covers.contains(&url) {
                                covers.push(url);
                            }
                        }
                        (!covers.is_empty()).then_some((p, covers, names))
                    });
                }
                while let Some(r) = set.join_next().await {
                    got.extend(r.ok().flatten());
                }
            }
            got
        };
        fetch(cx, job, move |this, got, cx| {
            for (p, covers, names) in got {
                this.art.insert(p, (covers, names, now));
            }
            cx.notify();
            this.load_art(sec + 1, cx);
        });
    }

    /// Each section's rows of posters, one list row each.
    pub(super) fn mood_rows(&self) -> Vec<(usize, usize)> {
        let moods = self.moods.as_deref().unwrap_or_default();
        let rows = |s: usize| {
            let n = moods[s].items.len();
            n.div_ceil(tile_grid(TILE_W, self.width, n).0)
        };
        (0..moods.len()).flat_map(|s| (0..rows(s)).map(move |r| (s, r))).collect()
    }

    /// Row `r` of section `s`'s posters; its first row carries the section's heading.
    pub(super) fn mood_row(
        &self,
        s: usize,
        r: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(moods) = &self.moods else { return div() };
        let sec = &moods[s];
        let (cols, w) = tile_grid(TILE_W, self.width, sec.items.len());
        let head = (r == 0).then(|| cards::heading(sec.title.clone(), None, cx));
        let mut tiles: Vec<AnyElement> = Vec::new();
        for (i, m) in sec.items.iter().enumerate().skip(r * cols).take(cols) {
            let covers = self.art.get(&m.params).map_or(&[] as &[String], |a| &a.0);
            let covers = &covers[..covers.len().min(1)];
            let art = motion::resolve(&covers::collage(covers), window, cx).flatten();
            // The tile takes the colour of its cover.
            let tint = match covers.first().filter(|_| art.is_some()) {
                Some(url) => {
                    let first = BrowseItem {
                        thumbnail: Some(url.clone()),
                        ..super::super::detail::header_item()
                    };
                    let c = cards::tint_of(&first, window, cx);
                    // A mean of a photograph greys: the tile wants the colour it leans to.
                    Hsla { s: (c.s * 1.6).min(0.6), ..c }
                }
                None => mood_tint(m, cx),
            };
            let id: ElementId = SharedString::from(format!("mood-{s}-{i}")).into();
            let title = SharedString::from(m.title.clone());
            let (copy, picture) = (title.clone(), art.clone());
            let draw: Draw = Rc::new(move |look, _, _| {
                tile(&copy, tint, picture.clone(), w, look).into_any_element()
            });
            let (params, name) = (m.params.clone(), m.title.clone());
            let el = tile(&title, tint, art, w, Look::REST)
                .id(id.clone())
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    let page = Page::Grid {
                        id: MOODS_CATEGORY.into(),
                        params: Some(params.clone()),
                        title: name.clone(),
                    };
                    nav::go(page, cx)
                });
            tiles.push(hover::report_card(el, id, draw).into_any_element());
        }
        // Sections stand 40px apart (`gap-10`), rows of posters 16px.
        let top = match (r, s) {
            (0, 0) if self.recents.is_empty() => 8.,
            (0, _) => 40.,
            _ => GAP,
        };
        div().pt(px(top)).children(head).child(div().flex().gap(px(GAP)).children(tiles))
    }

    /// Moods & Genres while it loads.
    pub(super) fn moods_loading(&self) -> Div {
        let (cols, w) = tile_grid(TILE_W, self.width, 0);
        let top = if self.recents.is_empty() { 8. } else { 40. };
        div()
            .pt(px(top))
            .child(Skeleton::new().mb_4().h_6().w(px(176.)).rounded(theme::radius_md()))
            .children((0..3).map(|r| {
                div().flex().gap(px(GAP)).when(r > 0, |d| d.pt(px(GAP))).children((0..cols).map(
                    |_| {
                        Skeleton::new()
                            .w(px(w))
                            .h(px((w * TILE_RATIO).round()))
                            .rounded(theme::radius_xl())
                    },
                ))
            }))
    }
}

/// The covers and names kept from the last visits.
pub(super) fn kept_art(db: &topify_core::db::Db) -> HashMap<String, Art> {
    db.get_setting(ART_KEY).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}

/// A pill's box, lit by `t`. `over`: the hover layer's copy, opaque over the one it covers.
pub(super) fn pill(t: f32, over: bool, cx: &App) -> Div {
    let wash = cx.theme().foreground.opacity(0.06 + 0.07 * t);
    div()
        .relative()
        .flex_none()
        .h(px(PILL_H))
        .flex()
        .items_center()
        .gap_2()
        .rounded_full()
        .bg(if over { cx.theme().background.blend(wash) } else { wash })
        .text_sm()
}

/// A recent search: a small round picture of what it found first, the words, and the X.
fn recent_pill(query: &str, face: Option<&BrowseItem>, t: f32, over: bool, cx: &App) -> Div {
    let (fg, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
    let round = px(PILL_ART / 2.);
    let picture = match face.filter(|f| f.thumbnail.is_some()) {
        Some(f) => {
            let song = SongItem { thumbnail: f.thumbnail.clone(), ..Default::default() };
            cover(&song, PILL_ART, round, 120, cx)
        }
        None => div()
            .size(px(PILL_ART))
            .h_flex()
            .justify_center()
            .child(icon("Search01Icon").size_3p5().text_color(muted))
            .into_any_element(),
    };
    pill(t, over, cx)
        .pl_1()
        .pr(px(PILL_H))
        .child(div().flex_none().size(px(PILL_ART)).child(picture))
        .child(div().max_w(px(220.)).truncate().child(query.to_owned()))
        .child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .size(px(PILL_H))
                .h_flex()
                .justify_center()
                .child(icon("Cancel01Icon").size_3().text_color(muted.blend(fg.opacity(0.6 * t)))),
        )
}

/// YouTube's colour for a mood, dark enough for white words: what its poster shows until its covers
/// have loaded, and without any.
fn mood_tint(m: &Mood, cx: &App) -> Hsla {
    cards::shade(hex(&m.color).map_or(cx.theme().primary, Into::into))
}

/// A category's tile `w` wide: its name over its cover's colour, the cover flush in the bottom right
/// corner. Under the pointer the cover leans in and the tile lightens.
fn tile(
    title: &SharedString,
    tint: Hsla,
    art: Option<Arc<RenderImage>>,
    w: f32,
    look: Look,
) -> Div {
    let h = (w * TILE_RATIO).round();
    let side = (h * TILE_ART).round();
    let (radius, white) = (theme::radius_xl(), gpui::white());
    let corners = Corners { top_left: radius, bottom_right: radius, ..Default::default() };
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(radius)
        .bg(tint.blend(white.opacity(0.08 * look.t)))
        .children(art.map(|art| {
            div().absolute().right_0().bottom_0().size(px(side)).child(cards::layer(
                art,
                corners,
                1. + 0.05 * look.zoom,
            ))
        }))
        .child(
            div()
                .absolute()
                .top_3()
                .left_4()
                .right_4()
                .font_family(theme::heading())
                .font_weight(FontWeight::BOLD)
                .text_size(px(18.))
                .line_height(px(22.))
                .line_clamp(2)
                .text_ellipsis()
                .text_color(white)
                .child(title.clone()),
        )
}

/// YouTube's `#rrggbb` for a tile.
fn hex(s: &str) -> Option<Rgba> {
    let v = u32::from_str_radix(s.strip_prefix('#')?, 16).ok().filter(|_| s.len() == 7)?;
    Some(gpui::rgb(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::detail::header_item;

    #[test]
    fn a_recent_search_moves_to_the_front_once_and_the_list_stays_short() {
        let mut recent = Recents { list: Vec::new(), faces: HashMap::new() };
        assert!(!recent.note("   ", None), "a blank query is not a search");
        assert!(!recent.note("https://youtu.be/x", None), "nor is a link");
        let face = BrowseItem { title: "Radiohead".into(), ..header_item() };
        recent.note("radiohead", Some(&face));
        recent.note("daft punk", None);
        recent.note("  RadioHead ", None);
        assert_eq!(recent.list, ["RadioHead", "daft punk"]);
        assert_eq!(recent.faces["radiohead"].title, "Radiohead", "its picture stays with it");
        recent.note("lo   fi  beats", None);
        assert_eq!(recent.list[0], "lo fi beats");
        for i in 0..30 {
            recent.note(&format!("q{i}"), None);
        }
        assert_eq!((recent.list.len(), recent.list[0].as_str()), (MAX_RECENT, "q29"));
        assert!(recent.faces.is_empty(), "a search that fell off the list takes its picture along");
    }

    #[test]
    fn mood_tiles_fill_the_width() {
        assert_eq!(tile_grid(224., 223., 9).0, 1);
        assert_eq!(tile_grid(224., 992., 0), (4, 236.));
        // Six across, not five and one alone; too few to fill a row keep their size.
        assert_eq!((tile_grid(264., 1632., 6).0, tile_grid(264., 1632., 3).0), (6, 5));
        // An odd count never folds to one a row where two fit.
        assert_eq!(tile_grid(240., 528., 5).0, 2);
        assert_eq!(hex("#ff8000").map(|c| (c.r, c.b)), Some((1., 0.)));
        assert!(hex("ff8000").is_none() && hex("#ff80").is_none());
    }
}
