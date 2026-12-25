//! What plays, on the plate at the page's right: where it plays from, the cover, the song and its
//! artists, the lines being sung, and the song after it. The queue and the lyrics take the same
//! plate when the bar's buttons ask for them (`frame::side`).

use std::sync::Arc;

use gpui::{
    div, prelude::*, px, Anchor, App, Context, Div, Entity, FontWeight, IntoElement, MouseButton,
    ScrollHandle, SharedString, Window,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::menu::DropdownMenu as _;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _};
use innertube::{Rating, SongItem};
use topify_core::state::AppState;

use super::nav::{self, Page};
use super::tracks::{self, Hi};
use super::widgets::*;
use super::{engine, frame, lyrics, motion, Models, Panels};
use crate::i18n::t;
use crate::model::{NowLyrics, Playback, Queue};
use crate::theme;

/// Kept open or shut between runs.
pub(super) const KEY: &str = "native_now_side";
const PAD: f32 = 16.;

pub(super) struct NowSide {
    state: Arc<AppState>,
    playback: Entity<Playback>,
    queue: Entity<Queue>,
    panels: Entity<Panels>,
    lyrics: Entity<NowLyrics>,
    /// The lyrics' card: its own view, so a sweep redraws it alone.
    words: Entity<lyrics::CardLyrics>,
    /// The song drawn, so a position tick redraws nothing.
    drawn: Option<String>,
    scroll: ScrollHandle,
}

impl NowSide {
    pub(super) fn new(
        state: Arc<AppState>,
        models: &Models,
        panels: Entity<Panels>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&models.playback, |this: &mut Self, _, cx| {
            let song = this.playback.read(cx).now.as_ref().map(|s| s.video_id.clone());
            if song != this.drawn {
                this.scroll.set_offset(Default::default());
                this.drawn = song;
                cx.notify();
            }
        })
        .detach();
        cx.observe(&models.queue, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.lyrics, |_, _, cx| cx.notify()).detach();
        cx.observe(&panels, |_, _, cx| cx.notify()).detach();
        NowSide {
            state,
            playback: models.playback.clone(),
            queue: models.queue.clone(),
            panels,
            lyrics: models.lyrics.clone(),
            words: cx.new(|cx| lyrics::CardLyrics::new(models, cx)),
            drawn: None,
            scroll: ScrollHandle::new(),
        }
    }

    fn set(&self, f: fn(&mut Panels)) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) {
        let panels = self.panels.clone();
        move |_, _, cx| {
            panels.update(cx, |p, cx| {
                f(p);
                cx.notify();
            })
        }
    }

    /// A card under the song: its name, a way to the whole thing, then `body`.
    fn card(
        &self,
        id: &'static str,
        name: String,
        open: fn(&mut Panels),
        body: Div,
        cx: &App,
    ) -> Div {
        let fg = cx.theme().foreground;
        div()
            .mt_4()
            .p_4()
            .rounded(theme::radius_xl())
            .bg(fg.opacity(0.06))
            .child(
                div()
                    .mb_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(name),
                    )
                    .child(
                        icon_button(
                            id,
                            "ArrowRight01Icon",
                            16.,
                            t("common.see_all"),
                            cx.theme().muted_foreground,
                            cx,
                            self.set(open),
                        )
                        .size(px(24.)),
                    ),
            )
            .child(body)
    }
}

impl Render for NowSide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let q = self.queue.read(cx);
        let Some(now) = self.playback.read(cx).now.clone() else { return div() };
        // The queue's row knows the album and the artists' pages; the event that names the song
        // does not.
        let song = q
            .items
            .get(q.current)
            .filter(|r| r.video_id == now.video_id)
            .cloned()
            .unwrap_or_else(|| now.clone());
        let next = q.items.get(q.current + 1).cloned();
        let next_at = q.current + 1;
        let from = super::queue::playing_from(q).map(|(_, label)| label);
        let theme = cx.theme();
        let (fg, muted, primary) = (theme.foreground, theme.muted_foreground, theme.primary);
        let side = frame::PANEL_W - 2. * PAD - 2.;
        let local = topify_core::local::is_local_song(&song.video_id);
        let album = song.album_id.clone().filter(|_| !local);

        let head = div()
            .flex_none()
            .h(px(52.))
            .pl(px(PAD))
            .pr_2()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(from.unwrap_or_else(|| t("player.now_playing"))),
            )
            .child(icon_button(
                "side-expand",
                "Maximize01Icon",
                16.,
                t("player.open_player"),
                muted,
                cx,
                self.set(|p| p.set_player(true)),
            ))
            .child(icon_button(
                "side-close",
                "Cancel01Icon",
                16.,
                t("common.close"),
                muted,
                cx,
                self.set(Panels::toggle_side),
            ));

        let radius = theme::radius_md();
        let art = motion::crossfade(
            "side-cover",
            &song.video_id,
            &[cover_src(&song, 720), cover_src(&song, 120)],
            motion::CROSSFADE,
            &motion::hover_curve(),
            window,
            cx,
            move |art, _, cx| match art {
                Some(a) => motion::art(a).size(px(side)).rounded(radius).into_any_element(),
                None => placeholder(px(side), radius, cx).into_any_element(),
            },
        );
        let art = div()
            .id("side-cover")
            .flex_none()
            .size(px(side))
            .cursor_pointer()
            .on_click(self.set(|p| p.set_player(true)))
            .child(art);

        let title = SharedString::from(song.title.clone());
        let title = div()
            .id("side-title")
            .truncate()
            .font_family(theme::heading())
            .text_size(px(20.))
            .font_weight(FontWeight::BOLD)
            .tooltip({
                let title = title.clone();
                move |window, cx| Tooltip::new(title.clone()).build(window, cx)
            })
            .when_some(album, |d, id| {
                d.cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(move |_, _, cx| nav::go(Page::Album(id.clone()), cx))
            })
            .child(title);
        let liked = super::rating::rating_of(&song, cx) == Rating::Like;
        let (like, menu) = (song.clone(), song.clone());
        let more = button("side-more")
            .custom(ghost(muted, cx))
            .icon(Icon::new(Hi("MoreHorizontalIcon")))
            .with_size(px(18. / 0.75))
            .size(px(32.))
            .tooltip(t("a11y.track_options"))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |m, window, cx| {
                tracks::track_menu(m, &menu, tracks::From::Bar, window, cx)
            });
        let info = div()
            .mt_4()
            .flex()
            .items_center()
            .gap_1()
            .child(div().flex_1().min_w_0().child(title).child(
                div().text_sm().text_color(muted).child(artist_line(
                    "side-artist",
                    &song,
                    Some(muted),
                    cx,
                )),
            ))
            .when(!local, |d| {
                d.child(icon_button(
                    "side-like",
                    if liked { "FavouriteIconFill" } else { "FavouriteIcon" },
                    18.,
                    t("common.like"),
                    if liked { primary } else { muted },
                    cx,
                    move |_, _, cx| super::rating::toggle_like(&like, cx),
                ))
            })
            .child(more);

        let lyrics = lyrics::has_card(self.lyrics.read(cx), self.playback.read(cx)).then(|| {
            let size = gpui::StyleRefinement::default().w_full().h(px(lyrics::CARD_HEIGHT));
            let words = div().child(gpui::AnyView::from(self.words.clone()).cached(size));
            self.card("side-lyrics", t("player.lyrics"), Panels::open_words, words, cx)
        });
        let next = next.map(|s| {
            let row = self.next(next_at, &s, cx);
            self.card("side-queue", t("player.up_next"), Panels::toggle_queue, row, cx)
        });
        div().size_full().flex().flex_col().text_color(fg).child(head).child(
            div()
                .id("side-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .px(px(PAD))
                .pb(px(PAD))
                .child(art)
                .child(info)
                .children(lyrics)
                .children(next),
        )
    }
}

impl NowSide {
    /// The song after this one; a click skips to it.
    fn next(&self, at: usize, song: &SongItem, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let state = self.state.clone();
        let wash = cx.theme().foreground.opacity(0.06);
        div().mx(px(-8.)).mb(px(-8.)).child(
            div()
                .id("side-next")
                .p_2()
                .flex()
                .items_center()
                .gap_3()
                .rounded(theme::radius_md())
                .cursor_pointer()
                .hover(move |s| s.bg(wash))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, _| {
                    engine(&state, move |st| {
                        Box::pin(async move { st.play_index_at(at, None).await })
                    })
                })
                .child(cover(song, 44., theme::radius_md(), 96, cx))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child(song.title.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(muted)
                                .child(song.artists.clone()),
                        ),
                ),
        )
    }
}
