//! All: the top result beside four songs, then a row each of artists, albums, playlists and videos.

use gpui::{div, prelude::*, px, Context, Div};
use gpui_component::skeleton::Skeleton;
use innertube::BrowseItem;

use super::super::{cards, skeleton};
use super::top::top_card;
use super::{Cat, Row, SearchPage, CATS};
use crate::i18n::t;
use crate::theme;

/// The gap between panels.
pub(super) const GAP: f32 = 24.;
/// The songs beside the top result, and the height of their rows, which its plate fills.
const ROWS: usize = 4;
const TOP_H: f32 = 56. * ROWS as f32;
/// The content width from which the songs stand beside the top result.
const BESIDE: f32 = 540.;

/// How wide the top result's plate is on a page `w` wide, and whether the songs go beside it.
fn split(w: f32) -> (f32, bool) {
    match w < BESIDE {
        true => (w, false),
        false => ((0.42 * w).min(440.).round(), true),
    }
}

impl SearchPage {
    /// The songs beside the top result, by their place in the songs: the one it already is does not
    /// show again.
    pub(super) fn board_songs_shown(&self) -> Vec<usize> {
        let top = self.top().map(|i| i.id.as_str());
        let songs = self.song_rows.iter().enumerate();
        let songs = songs.filter(|(_, s)| top != Some(s.video_id.as_str())).map(|(i, _)| i);
        songs.take(ROWS).collect()
    }

    /// The videos on the board: one row of them.
    pub(super) fn board_videos_shown(&self) -> Vec<BrowseItem> {
        self.some(Cat::Videos, cards::wide_columns(self.width))
    }

    pub(super) fn board_rows(&self) -> Vec<Row> {
        let has = |cat| !self.some(cat, 1).is_empty();
        let mut rows = Vec::new();
        if self.top().is_some() || !self.song_rows.is_empty() {
            rows.push(Row::Top);
        }
        for cat in [Cat::Artists, Cat::Albums, Cat::Playlists, Cat::Videos] {
            rows.extend(has(cat).then_some(Row::Shelf(cat)));
        }
        rows
    }

    /// The top result and the songs, beside each other where there is room.
    pub(super) fn board_top(&mut self, cx: &mut Context<Self>) -> Div {
        let (w, beside) = split(self.width);
        let top = self.top().cloned();
        let songs = self.board_songs_shown();
        let plate = top.map(|i| {
            div()
                .flex_none()
                .child(cards::heading(t("common.top_result"), None, cx))
                .child(top_card(&i, w, TOP_H, cx))
        });
        div()
            .flex()
            .when(!beside, |d| d.flex_col())
            .gap(px(GAP))
            .children(plate)
            .when(!songs.is_empty(), |d| {
                d.child(div().flex_1().min_w_0().child(self.board_songs(&songs, cx)))
            })
    }

    /// The songs under their heading and See all.
    fn board_songs(&self, songs: &[usize], cx: &mut Context<Self>) -> Div {
        let more = self.see_all(Cat::Songs, cx);
        let near = |i: usize| (i.checked_sub(1).map(|i| songs[i]), songs.get(i + 1).copied());
        let rows = songs.iter().enumerate();
        div()
            .child(cards::heading(t("common.songs"), Some(&more), cx))
            // The rows' covers line up with the heading: a row pads its own by 8 px.
            .child(
                div()
                    .mx(px(-8.))
                    .children(rows.map(|(i, &s)| self.song("songs", s, near(i), false, cx))),
            )
    }

    /// One row of `cat` across the page, under its heading and See all. The unfiltered search finds a few
    /// of each: a row they do not fill asks for the category's own.
    pub(super) fn board_shelf(&mut self, cat: Cat, cx: &mut Context<Self>) -> Div {
        let w = self.width;
        let cols = match cat {
            Cat::Videos => cards::wide_columns(w),
            _ => cards::columns(w),
        };
        let items = self.some(cat, cols);
        if cat != Cat::Videos && items.len() < cols && !self.feeds[cat as usize].asked {
            self.load_on(cat, cx);
        }
        let title = t(CATS.iter().find(|(c, _)| *c == cat).map_or("", |(_, k)| k));
        let more = self.see_all(cat, cx);
        let head = cards::heading(title, Some(&more), cx);
        let row = match cat {
            Cat::Videos => self.video_row("search-video", &items, 0, cols, cx),
            _ => cards::grid_row(cat.key(), &items, 0, cols, w, cx),
        };
        div().child(head).child(row)
    }

    /// Row `r` of `items`' cards, `cols` across the page, each one to tick.
    fn video_row(
        &self,
        key: &str,
        items: &[BrowseItem],
        r: usize,
        cols: usize,
        cx: &Context<Self>,
    ) -> Div {
        cards::video_row(key, items, r, cols, self.width, cx, |item, card, w, h| {
            self.pickable(item, card, (w, h, theme::radius_md()), cx)
        })
    }

    /// Row `r` of the grid on a category's own tab.
    pub(super) fn grid_row(&self, r: usize, cx: &mut Context<Self>) -> Div {
        let (items, w, cols) = (self.grid(), self.width, self.grid_columns(self.width));
        match self.cat {
            Cat::Videos => self.video_row("search-card", items, r, cols, cx),
            _ => cards::grid_row("search-card", items, r, cols, w, cx),
        }
    }

    /// The board while the search is out.
    pub(super) fn board_skeleton(&self) -> Div {
        let (w, beside) = split(self.width);
        let line = || Skeleton::new().h_6().w(px(120.)).mb_4().rounded(theme::radius_md());
        let plate = Skeleton::new().w(px(w)).h(px(TOP_H)).rounded(theme::radius_xl());
        div()
            .child(
                div()
                    .flex()
                    .when(!beside, |d| d.flex_col())
                    .gap(px(GAP))
                    .child(div().flex_none().child(line()).child(plate))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(line())
                            .children((0..ROWS).map(|_| skeleton::row(true))),
                    ),
            )
            .child(line().mt_10())
            .child(skeleton::grid(cards::columns(self.width), self.width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_songs_go_under_the_top_result_on_a_narrow_page() {
        assert_eq!(split(500.), (500., false));
        assert_eq!(split(600.), (252., true));
        assert_eq!(split(1600.), (440., true));
    }
}
