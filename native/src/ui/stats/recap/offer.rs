//! Two ways into the Recap in its season: Home's card, shown once a year to whoever has a play in
//! it (the stats page is easy to never open), and the stats page's banner, which stays.

use std::sync::Arc;

use gpui::{div, prelude::*, px, rgb, App, Context, Div, FontWeight, Hsla, Render, Window};
use topify_core::state::AppState;

use super::super::super::nav::Page;
use super::super::super::widgets::{icon, icon_button};
use super::{count, fetch, motion, nav, open, season, year, INK, PINK, SEEN_KEY};
use crate::i18n::{t, tf};
use crate::theme;

pub(in crate::ui) struct Offer {
    shown: bool,
    year: i32,
}

impl Offer {
    pub(in crate::ui) fn new(state: Arc<AppState>, cx: &mut Context<Self>) -> Self {
        let year = season().unwrap_or_default();
        let seen = state.db.get_setting(SEEN_KEY).as_deref() == Some(year.to_string().as_str());
        if year > 0 && !seen {
            let st = state.clone();
            let job = async move { count(&st, year::window(year), 1).plays };
            fetch(cx, job, move |this: &mut Self, plays, cx| {
                // Opened meanwhile from somewhere else: nothing left to tell.
                let seen = state.db.get_setting(SEEN_KEY);
                if plays > 0 && seen.as_deref() != Some(year.to_string().as_str()) {
                    state.db.set_setting(SEEN_KEY, &year.to_string());
                    this.shown = true;
                    cx.notify();
                }
            });
        }
        Offer { shown: false, year }
    }
}

fn title(year: i32) -> String {
    tf("recap.banner_title", &[("year", &year.to_string())])
}

/// "Open Recap", in the card's ink.
fn enter(id: &'static str, then: impl Fn(&mut App) + 'static) -> impl IntoElement {
    let (ink, pink) = (Hsla::from(rgb(INK)), Hsla::from(rgb(PINK)));
    div()
        .id(id)
        .flex_none()
        .h(px(36.))
        .px_4()
        .flex()
        .items_center()
        .gap_1()
        .rounded_full()
        .cursor_pointer()
        .bg(ink)
        .text_color(pink)
        .text_sm()
        .font_weight(FontWeight::BOLD)
        .hover(|s| s.opacity(0.9))
        .on_click(move |_, _, cx| {
            then(cx);
            open(cx);
        })
        .child(t("recap.open"))
        .child(icon("ArrowRight01Icon").size(px(16.)).text_color(pink))
}

/// The stats page's way in, all season.
pub(in crate::ui) fn banner() -> Option<Div> {
    let year = season()?;
    Some(
        div()
            .mt_6()
            .p_5()
            .rounded(theme::radius_2xl())
            .bg(rgb(PINK))
            .text_color(rgb(INK))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .min_w_0()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child(title(year)))
                    .child(div().text_sm().child(t("recap.banner_body"))),
            )
            .child(enter("stats-recap", |_| {})),
    )
}

impl Render for Offer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let home = cx.global::<nav::Ui>().nav.read(cx).page == Page::Home;
        let on = self.shown && home;
        let (dur, ease) = (motion::normal(cx), motion::enter(cx));
        let t_in = motion::follow("recap-offer", on, dur, ease, false, window, cx);
        if t_in <= 0. {
            return div();
        }
        let this = cx.entity().downgrade();
        let shut = move |cx: &mut App| {
            let _ = this.update(cx, |o, cx| {
                o.shown = false;
                cx.notify();
            });
        };
        let ink = Hsla::from(rgb(INK));
        let dismiss = shut.clone();
        div()
            .absolute()
            .right(px(24.))
            // Above the player bar's card when it is up.
            .bottom(px(24. + super::super::super::foot(cx) - 12. * (1. - t_in)))
            .opacity(t_in)
            .w(px(340.))
            .p_4()
            .rounded(theme::radius_2xl())
            .occlude()
            .bg(rgb(PINK))
            .text_color(ink)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .child(title(self.year)),
                    )
                    .child(icon_button(
                        "recap-offer-close",
                        "Cancel01Icon",
                        16.,
                        t("a11y.close"),
                        ink,
                        cx,
                        move |_, _, cx| dismiss(cx),
                    )),
            )
            .child(div().mt_1().text_sm().child(t("recap.banner_body")))
            .child(div().mt_4().flex().child(enter("recap-offer-open", shut)))
    }
}
