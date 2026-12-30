//! The slides' pieces: a poster each, a picture beside its words from 900 px wide and over them
//! below that.

use gpui::{
    canvas, div, img, point, prelude::*, px, size, AnyElement, Bounds, Context, Div, FontWeight,
    ObjectFit, PathBuilder, Pixels, Stateful, Window,
};
use topify_core::stats::{Stats, TopSong};

use super::super::super::covers;
use super::super::super::playlists;
use super::super::super::widgets::{icon, thumb};
use super::super::{busiest, dayparts, heat, listened, percent, play_source, PARTS};
use super::*;

/// A slide's content is never wider.
const MAX_W: f32 = 1200.;
const GAP: f32 = 64.;
/// Room for the arrows at both sides, and for the bar at the top.
const SIDE: f32 = 88.;
const HEAD: f32 = 72.;

/// What a slide draws with: its colours, its age and the room it has.
#[derive(Clone, Copy)]
struct Stage {
    p: Paint,
    age: f32,
    /// The picture's side.
    art: f32,
    /// The words' width.
    col: f32,
    wide: bool,
    vh: f32,
}

impl Stage {
    fn new(p: Paint, age: f32, window: &Window) -> Self {
        let vp = crate::ui::page_size(window);
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height) - TOP);
        let wide = vw >= 900.;
        let room = (vw - 2. * SIDE).min(MAX_W);
        let art = if wide { (vh * 0.5).min(room * 0.42).min(480.) } else { (vh * 0.32).min(room) };
        Stage { p, age, art, col: if wide { room - art - GAP } else { room }, wide, vh }
    }

    /// How far the piece at `order` has come in.
    fn come(&self, order: f32) -> f32 {
        let t = ((self.age - 0.1 - order * 0.07) / 0.5).clamp(0., 1.);
        1. - (1. - t).powi(3)
    }

    /// `el` rising into place as it fades in.
    fn rise<E: Styled>(&self, order: f32, el: E) -> E {
        let t = self.come(order);
        el.relative().top(px(28. * (1. - t))).opacity(t)
    }

    /// A title's size from its length in the column's width.
    fn fit(&self, text: &str) -> f32 {
        let share = match text.chars().count() {
            0..=8 => 0.16,
            9..=14 => 0.12,
            15..=22 => 0.095,
            23..=34 => 0.075,
            35..=50 => 0.06,
            _ => 0.05,
        };
        (self.col * share).clamp(28., 96.)
    }

    fn kicker(&self, order: f32, text: String) -> Div {
        self.rise(
            order,
            div().flex().child(
                div()
                    .rounded_full()
                    .border_2()
                    .border_color(self.p.ink)
                    .px(px(14.))
                    .py(px(3.))
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(text),
            ),
        )
    }

    fn lead(&self, order: f32, text: String) -> Div {
        self.rise(
            order,
            div().text_xl().font_weight(FontWeight::MEDIUM).text_color(self.p.ink.opacity(0.85)),
        )
        .child(text)
    }

    fn title(&self, order: f32, text: String) -> Div {
        let size = self.fit(&text);
        self.rise(
            order,
            div()
                .text_size(px(size))
                .line_height(px(size * 1.06))
                .font_weight(FontWeight::BOLD)
                .line_clamp(3),
        )
        .child(text)
    }

    /// A small label over a list.
    fn label(&self, order: f32, text: String) -> Div {
        self.rise(
            order,
            div().text_sm().font_weight(FontWeight::BOLD).text_color(self.p.ink.opacity(0.75)),
        )
        .child(text)
    }

    /// A line on a plate of the ink.
    fn plate(&self, order: f32, text: String) -> Div {
        self.rise(
            order,
            div().flex().child(
                div()
                    .rounded(px(18.))
                    .bg(self.p.ink)
                    .text_color(self.p.bg)
                    .px_4()
                    .py_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text),
            ),
        )
    }

    /// A picture's place in a list, in the loud colour.
    fn place(&self, n: usize) -> Div {
        div()
            .size(px(28.))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(self.p.pop)
            .text_color(self.p.pop_ink)
            .text_sm()
            .font_weight(FontWeight::BOLD)
            .child(n.to_string())
    }

    /// The picture at `src`, `side` square, or the mark on the ink.
    fn cover(&self, src: Option<&str>, side: f32, radius: Pixels) -> AnyElement {
        let Paint { bg, ink, .. } = self.p;
        let none = move || {
            div()
                .size(px(side))
                .flex_none()
                .rounded(radius)
                .bg(ink)
                .flex()
                .items_center()
                .justify_center()
                .child(icon("LogoMark").size(px(side * 0.4)).text_color(bg.opacity(0.5)))
                .into_any_element()
        };
        let want = if side > 200. { 544 } else { 226 };
        let src = match src {
            Some(url) if url.starts_with("http") => covers::net_at(thumb(url, want), side, side),
            Some(path) if std::path::Path::new(path).is_absolute() => {
                covers::disk_at(std::path::Path::new(path).into(), side, want)
            }
            _ => return none(),
        };
        img(src)
            .size(px(side))
            .flex_none()
            .rounded(radius)
            .object_fit(ObjectFit::Cover)
            .with_fallback(none)
            .into_any_element()
    }

    /// The cover in the poster's corner treatment, with a shadow and its #1.
    fn hero(&self, src: Option<&str>, round: bool, badge: Option<&str>) -> Div {
        let radius = if round { px(self.art / 2.) } else { px(20.) };
        let side = (self.art * 0.27).clamp(64., 120.);
        let sticker = badge.map(|text| {
            div()
                .absolute()
                .top(px(-side * 0.35))
                .left(px(-side * 0.35))
                .opacity(self.come(6.))
                .child(self.sticker(text.to_owned(), side, side * 0.34))
        });
        self.rise(2., div().size(px(self.art)).flex_none())
            .rounded(radius)
            .shadow_2xl()
            .child(self.cover(src, self.art, radius))
            .children(sticker)
    }

    /// Words on a starburst.
    fn sticker(&self, text: String, side: f32, text_size: f32) -> Div {
        let fill = self.p.pop;
        div()
            .relative()
            .size(px(side))
            .flex()
            .items_center()
            .justify_center()
            .text_color(self.p.pop_ink)
            .child(
                canvas(
                    |_, _, _| {},
                    move |b: Bounds<Pixels>, _, window, _| {
                        let r = f32::from(b.size.width) / 2.;
                        let c = b.center();
                        let mut path = PathBuilder::fill();
                        for (i, (x, y)) in star(16, 0.84).enumerate() {
                            let at = point(c.x + px(x * r), c.y + px(y * r));
                            if i == 0 {
                                path.move_to(at)
                            } else {
                                path.line_to(at)
                            }
                        }
                        path.close();
                        if let Ok(path) = path.build() {
                            window.paint_path(path, fill);
                        }
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(
                div()
                    .relative()
                    .max_w(px(side * 0.72))
                    .text_center()
                    .text_size(px(text_size))
                    .line_height(px(text_size * 1.05))
                    .font_weight(FontWeight::BOLD)
                    .child(text),
            )
    }

    /// Dots that shrink away from two corners.
    fn halftone(&self) -> impl IntoElement {
        let ink = self.p.ink.opacity(0.12);
        canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, _| {
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                let reach = h * 0.55;
                let step = 22.;
                let n = (reach / step) as i32;
                for (cx, cy, sx, sy) in [(w, 0., -1., 1.), (0., h, 1., -1.)] {
                    for (i, j) in (0..=n).flat_map(|i| (0..=n).map(move |j| (i, j))) {
                        let (dx, dy) = (i as f32 * step + 8., j as f32 * step + 8.);
                        let r = 5. * (1. - dx.hypot(dy) / reach);
                        if r < 0.7 {
                            continue;
                        }
                        let at = point(
                            b.origin.x + px(cx + sx * dx - r),
                            b.origin.y + px(cy + sy * dy - r),
                        );
                        let dot = Bounds::new(at, size(px(2. * r), px(2. * r)));
                        window.paint_quad(gpui::fill(dot, ink).corner_radii(px(r)));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    /// A picture beside its words, both in the middle of the slide.
    fn pair(&self, art: impl IntoElement, words: Div) -> Div {
        div()
            .w_full()
            .min_h(px(self.vh))
            .px(px(SIDE))
            .py(px(HEAD))
            .flex()
            .items_center()
            .justify_center()
            .when(!self.wide, |d| d.flex_col().gap(px(32.)))
            .when(self.wide, |d| d.gap(px(GAP)))
            .child(art)
            .child(words.w(px(self.col)).min_w_0().flex_none())
    }

    /// Everything in one centred column.
    fn middle(&self, body: Div) -> Div {
        div()
            .w_full()
            .min_h(px(self.vh))
            .px(px(SIDE))
            .py(px(HEAD))
            .flex()
            .items_center()
            .justify_center()
            .child(body.flex().flex_col().items_center().text_center().max_w(px(960.)).w_full())
    }

    fn fact(&self, order: f32, mark: &str, label: String, value: String, more: String) -> Div {
        let Paint { bg, ink, .. } = self.p;
        self.rise(order, div().flex_1().min_w(px(190.)))
            .rounded(px(18.))
            .bg(ink)
            .text_color(bg)
            .text_left()
            .px_5()
            .py_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(bg.opacity(0.8))
                    .child(icon(mark).size(px(15.)).text_color(bg.opacity(0.8)))
                    .child(label),
            )
            .child(div().mt_1().text_2xl().font_weight(FontWeight::BOLD).child(value))
            .child(div().text_sm().text_color(bg.opacity(0.8)).child(more))
    }

    fn pill(&self, id: &'static str, mark: &str, label: String, filled: bool) -> Stateful<Div> {
        let Paint { ink, pop, pop_ink, .. } = self.p;
        let text = if filled { pop_ink } else { ink };
        div()
            .id(id)
            .h(px(46.))
            .px(px(22.))
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .rounded_full()
            .cursor_pointer()
            .font_weight(FontWeight::BOLD)
            .text_color(text)
            .border_2()
            .map(|d| match filled {
                true => d.bg(pop).border_color(pop).hover(|s| s.opacity(0.9)),
                false => d.border_color(ink.opacity(0.5)).hover(move |s| s.bg(ink.opacity(0.1))),
            })
            .child(icon(mark).size(px(18.)).text_color(text))
            .child(label)
    }

    /// Rows of songs: a place or none, the cover, the title over the artist, the plays.
    fn songs(&self, order: f32, songs: &[TopSong], from: Option<usize>, side: f32) -> Div {
        div().flex().flex_col().gap(px(12.)).children(songs.iter().enumerate().map(|(i, s)| {
            self.rise(order + i as f32, div().flex().items_center().gap_4())
                .children(from.map(|n| self.place(n + i)))
                .child(self.cover(s.song.thumbnail.as_deref(), side, px(8.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::BOLD)
                                .child(s.song.title.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .text_color(self.p.ink.opacity(0.75))
                                .child(s.song.artists.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(self.p.ink.opacity(0.8))
                        .child(plays(s.plays)),
                )
        }))
    }
}

fn plays(n: i64) -> String {
    tf("library.play_count", &[("count", &grouped(n))])
}

/// Paper falling for as long as [`CONFETTI`], from a throw of its own per piece.
fn confetti(age: f32) -> impl IntoElement {
    let colours = [PINK, LEMON, VIOLET, RED, CREAM].map(|c| Hsla::from(rgb(c)));
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, _, window, _| {
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let fade = ((CONFETTI - age) / 0.6).clamp(0., 1.);
            for i in 0..90usize {
                let n = |k: usize| ((i * k) % 101) as f32 / 101.;
                let t = age - n(37) * 0.5;
                if t <= 0. {
                    continue;
                }
                let x = w * n(53) + (t * 3. + n(17) * 6.).sin() * 18.;
                let y = -20. + h * (0.35 + 0.5 * n(71)) * t * (0.6 + 0.25 * t);
                let (a, c) = (6. + 6. * n(29), colours[i % colours.len()]);
                // Turning over, seen from the front.
                let tall = a * 1.5 * (t * 6. + n(43) * 6.).cos().abs().max(0.15);
                let at = point(b.origin.x + px(x), b.origin.y + px(y));
                let piece = Bounds::new(at, size(px(a), px(tall)));
                window.paint_quad(gpui::fill(piece, c.opacity(fade)).corner_radii(px(1.5)));
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

impl Recap {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &self,
        slide: Slide,
        s: &Stats,
        p: Paint,
        age: f32,
        burst: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let g = Stage::new(p, age, window);
        let body = match slide {
            Slide::Intro => self.intro(g, s, cx),
            Slide::First => self.first(g, s),
            Slide::Time => self.time(g, s),
            Slide::Guess => self.guess(g, s, cx),
            Slide::Song => self.song(g, s),
            Slide::Artist => self.artist(g, s),
            Slide::Album => self.album(g, s),
            Slide::Clock => self.clock(g, s),
            Slide::Kind => self.listener(g, s),
            Slide::Outro => self.outro(g, s, cx),
        };
        let dots = matches!(slide, Slide::Intro | Slide::Time | Slide::Album | Slide::Kind);
        div()
            .size_full()
            .relative()
            .when(dots, |d| d.child(g.halftone()))
            // Its own scroll per slide, for a window too short for one.
            .child(
                div().id(("recap-slide", self.index)).size_full().overflow_y_scroll().child(body),
            )
            .when(burst < CONFETTI, |d| d.child(confetti(burst)))
            .into_any_element()
    }

    fn intro(&self, g: Stage, s: &Stats, cx: &mut Context<Self>) -> Div {
        let mut covers: Vec<&str> = Vec::new();
        for src in s.top_songs.iter().filter_map(|s| s.song.thumbnail.as_deref()) {
            if covers.len() < 4 && !covers.contains(&src) {
                covers.push(src);
            }
        }
        let side = (g.art - 14.) / 2.;
        let grid = div()
            .size(px(g.art))
            .flex_none()
            .relative()
            .flex()
            .flex_wrap()
            .gap(px(14.))
            .children(covers.iter().enumerate().map(|(i, src)| {
                g.rise(1. + i as f32, div()).rounded(px(16.)).shadow_xl().child(g.cover(
                    Some(src),
                    side,
                    px(16.),
                ))
            }))
            .child(
                div()
                    .absolute()
                    .top(px((g.art - g.art * 0.38) / 2.))
                    .left(px((g.art - g.art * 0.38) / 2.))
                    .opacity(g.come(7.))
                    .child(g.sticker(
                        tf("recap.intro_sticker", &[("count", &grouped(s.songs))]),
                        g.art * 0.38,
                        (g.art * 0.05).max(14.),
                    )),
            );
        let partial = s.first_at.filter(|at| *at > self.window.0).and_then(|at| {
            let day = chrono::TimeZone::timestamp_opt(&Local, at, 0).single()?.date_naive();
            Some(tf("recap.intro_partial", &[("date", &self.dates.full(day))]))
        });
        let size = (g.col * 0.36).min(220.);
        let words = div()
            .child(g.kicker(0., t("recap.intro_kicker")))
            .child(
                g.rise(1., div().text_size(px(size)).line_height(px(size)))
                    .font_weight(FontWeight::BOLD)
                    .child(self.year.to_string()),
            )
            .child(
                g.rise(3., div().mt_3().text_3xl())
                    .font_weight(FontWeight::BOLD)
                    .child(t("recap.intro_title")),
            )
            .children(partial.map(|line| g.rise(4., div().mt_3().max_w(px(440.))).child(line)))
            .child(
                g.rise(5., div().mt_8().flex()).child(
                    g.pill("recap-start", "ArrowRight01Icon", t("recap.start"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.go(1, cx))),
                ),
            );
        g.pair(grid, words)
    }

    fn first(&self, g: Stage, s: &Stats) -> Div {
        let Some(f) = &s.first_song else { return div() };
        let day = chrono::TimeZone::timestamp_opt(&Local, f.at, 0).single();
        let date = day.map(|d| self.dates.day_long(d.date_naive())).unwrap_or_default();
        let words = div()
            .child(g.kicker(0., t("recap.first_kicker")))
            .child(
                g.rise(1., div().mt_5().text_2xl())
                    .font_weight(FontWeight::BOLD)
                    .child(format!("{date}, {}", self.dates.clock(f.at))),
            )
            .child(g.lead(3., t("recap.first_lead")).mt_6())
            .child(g.title(4., f.song.title.clone()).mt_2())
            .child(g.lead(5., f.song.artists.clone()).mt_3());
        g.pair(g.hero(f.song.thumbnail.as_deref(), false, None), words)
    }

    fn time(&self, g: Stage, s: &Stats) -> Div {
        let total = minutes(s);
        // The minutes roll up to the total.
        let roll = 1. - (1. - ((g.age - 0.2) / 1.3).clamp(0., 1.)).powi(4);
        let shown = (total as f64 * f64::from(roll)).round() as i64;
        let size = (g.col + if g.wide { g.art } else { 0. }) * 0.17;
        let top = s.top_songs.first();
        let len = top.map_or(0, |s| year::length_of(s.song.duration.as_deref()));
        let line = match top {
            Some(song) if len > 0 && s.secs / len >= 2 => tf(
                "recap.time_repeat",
                &[("song", &song.song.title), ("count", &grouped(s.secs / len))],
            ),
            _ => tf("recap.time_hours", &[("hours", &listened(s.secs))]),
        };
        let (heard, of) = (s.days.len() as i64, self.day_count(s));
        let days = match heard >= of {
            true => t("recap.every_day"),
            false => tf("recap.active_days_of", &[("count", &grouped(of))]),
        };
        let run = year::longest_run(&s.days).to_string();
        let big = year::biggest_day(&s.days).map(|(day, secs)| {
            let (label, value) = (t("recap.biggest_day"), self.dates.day_short(day));
            g.fact(8., "MusicNote01Icon", label, value, listened(secs))
        });
        g.middle(
            div()
                .child(
                    g.rise(0., div().text_2xl())
                        .font_weight(FontWeight::BOLD)
                        .child(t("recap.time_lead")),
                )
                .child(
                    g.rise(1., div().mt_2().text_size(px(size)).line_height(px(size * 1.05)))
                        .font_weight(FontWeight::BOLD)
                        .child(grouped(shown)),
                )
                .child(
                    g.rise(2., div().text_3xl())
                        .font_weight(FontWeight::BOLD)
                        .child(t("recap.card_minutes")),
                )
                .child(g.lead(4., line).mt_5().max_w(px(680.)))
                .child(
                    div()
                        .mt(px(44.))
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .gap_3()
                        .child(g.fact(
                            6.,
                            "Calendar03Icon",
                            t("recap.active_days"),
                            grouped(heard),
                            days,
                        ))
                        .child(g.fact(
                            7.,
                            "FireIcon",
                            t("recap.longest_streak"),
                            run,
                            t("recap.active_days").to_lowercase(),
                        ))
                        .children(big),
                ),
        )
    }

    fn guess(&self, g: Stage, s: &Stats, cx: &mut Context<Self>) -> Div {
        let picked = self.picked.map(|(i, _)| i);
        let room = if g.wide { g.col + g.art } else { g.col };
        let side = ((room - 48.) / 3.).min(g.vh * 0.36).min(260.);
        let choices = self.order.iter().filter_map(|i| Some((*i, s.top_songs.get(*i)?)));
        let choices = choices.enumerate().map(|(at, (rank, song))| {
            let right = rank == 0;
            let ring = if picked.is_some() && right { g.p.pop } else { g.p.pop.opacity(0.) };
            g.rise(2. + at as f32, div().w(px(side)).flex_none())
                .when(picked.is_some() && !right, |d| d.opacity(0.45))
                .child(
                    div()
                        .id(("recap-guess", at))
                        .text_left()
                        .when(picked.is_none(), |d| {
                            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                this.picked = Some((rank, Instant::now()));
                                cx.notify();
                            }))
                        })
                        .child(div().rounded(px(20.)).border_4().border_color(ring).child(g.cover(
                            song.song.thumbnail.as_deref(),
                            side - 8.,
                            px(16.),
                        )))
                        .child(
                            div()
                                .mt_2()
                                .truncate()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .child(song.song.title.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .text_color(g.p.ink.opacity(0.7))
                                .child(song.song.artists.clone()),
                        ),
                )
        });
        let answer = picked.map(|i| {
            let said = if i == 0 { "recap.guess_right" } else { "recap.guess_wrong" };
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_5()
                .child(div().text_2xl().font_weight(FontWeight::BOLD).child(t(said)))
                .child(
                    g.pill("recap-reveal", "ArrowRight01Icon", t("recap.guess_reveal"), true)
                        .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                )
        });
        g.middle(
            div()
                .child(g.kicker(0., t("recap.guess_kicker")))
                .child(
                    g.rise(1., div().mt_4().text_size(px((room * 0.05).clamp(28., 54.))))
                        .font_weight(FontWeight::BOLD)
                        .child(t("recap.guess_title")),
                )
                .child(div().mt(px(36.)).flex().justify_center().gap(px(24.)).children(choices))
                // Kept while empty, so nothing moves under the pointer when the answer comes.
                .child(div().mt_8().min_h(px(48.)).children(answer)),
        )
    }

    fn song(&self, g: Stage, s: &Stats) -> Div {
        let Some(top) = s.top_songs.first() else { return div() };
        let time = listened(top.secs);
        let fact = tf("recap.song_fact", &[("plays", &plays(top.plays)), ("time", &time)]);
        let words = div()
            .child(g.kicker(0., t("recap.song_kicker")))
            .child(g.lead(1., t("recap.song_lead")).mt_4())
            .child(g.title(3., top.song.title.clone()).mt_1())
            .child(g.lead(4., top.song.artists.clone()).mt_2())
            .child(g.plate(5., fact).mt_4())
            .children(self.grid(g, s))
            .when(s.top_songs.len() > 1, |d| {
                let next = &s.top_songs[1..s.top_songs.len().min(5)];
                d.child(g.label(7., t("recap.runners_up")).mt_6().mb_3()).child(g.songs(
                    8.,
                    next,
                    Some(2),
                    44.,
                ))
            });
        g.pair(g.hero(top.song.thumbnail.as_deref(), false, Some("#1")), words)
    }

    /// The song of the year day by day, when it came back on enough days to make a picture.
    fn grid(&self, g: Stage, s: &Stats) -> Option<Div> {
        if self.song_days.len() < year::SONG_DAYS_MIN {
            return None;
        }
        let from = year::date_of(&s.days.first()?.0)?;
        let end = (self.window.1 - 1).min(Local::now().timestamp());
        let to = chrono::TimeZone::timestamp_opt(&Local, end, 0).single()?.date_naive();
        let weeks = year::weeks(&self.song_days, from, to);
        let max = self.song_days.iter().map(|(_, n)| *n).max()?;
        let step = (g.col / weeks.len() as f32).min(20.);
        let months = weeks.iter().enumerate().filter_map(|(i, w)| {
            let name = self.dates.month_short(w.month?, false);
            let at = px(i as f32 * step);
            Some(div().absolute().left(at).top_0().child(name))
        });
        let months: Vec<Div> = months.collect();
        let Paint { bg, ink, pop, .. } = g.p;
        let cells: Vec<(usize, usize, usize)> = weeks
            .iter()
            .enumerate()
            .flat_map(|(i, w)| {
                let day = move |(d, n): (usize, &Option<i64>)| n.map(|n| (i, d, heat(n, max)));
                w.days.iter().enumerate().filter_map(day).collect::<Vec<_>>()
            })
            .collect();
        let shades = [
            bg.blend(gpui::black().opacity(0.2)),
            motion::mix(ink, pop, 0.35),
            motion::mix(ink, pop, 0.6),
            motion::mix(ink, pop, 0.8),
            pop,
        ];
        let paint = canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, _| {
                let side = step * 0.84;
                for (i, d, shade) in &cells {
                    let at =
                        point(b.origin.x + px(*i as f32 * step), b.origin.y + px(*d as f32 * step));
                    let cell = Bounds::new(at, size(px(side), px(side)));
                    window
                        .paint_quad(gpui::fill(cell, shades[*shade]).corner_radii(px(side * 0.2)));
                }
            },
        );
        Some(
            g.rise(6., div().mt_6())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(ink.opacity(0.75))
                        .child(t("recap.song_grid")),
                )
                .child(div().relative().mt_2().h(px(18.)).text_xs().children(months))
                .child(paint.w(px(weeks.len() as f32 * step)).h(px(7. * step))),
        )
    }

    fn artist(&self, g: Stage, s: &Stats) -> Div {
        let Some(top) = s.top_artists.first() else { return div() };
        let face = |a: &TopArtist| {
            a.id.as_ref().and_then(|id| self.photos.get(id)).or(a.thumbnail.as_ref()).cloned()
        };
        let share = percent(top.secs as f64 / s.secs.max(1) as f64);
        let fact = tf("recap.artist_fact", &[("time", &listened(top.secs)), ("percent", &share)]);
        let rest = s.top_artists.iter().skip(1).take(4).enumerate().map(|(i, a)| {
            g.rise(6. + i as f32, div().w(px(96.)).flex().flex_col().items_center())
                .child(
                    div()
                        .relative()
                        .child(g.cover(face(a).as_deref(), 80., px(40.)))
                        .child(div().absolute().top(px(-4.)).left(px(-4.)).child(g.place(i + 2))),
                )
                .child(
                    div()
                        .mt_2()
                        .w_full()
                        .truncate()
                        .text_center()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(a.name.clone()),
                )
        });
        let words = div()
            .child(g.kicker(0., t("recap.artist_kicker")))
            .child(g.lead(1., t("recap.artist_lead")).mt_5())
            .child(g.title(3., top.name.clone()).mt_2())
            .child(g.lead(4., fact).mt_4())
            .child(div().mt(px(36.)).flex().flex_wrap().gap_4().children(rest));
        g.pair(g.hero(face(top).as_deref(), true, Some("#1")), words)
    }

    fn album(&self, g: Stage, s: &Stats) -> Div {
        let Some(top) = s.top_albums.first() else { return div() };
        let rest = s.top_albums.iter().skip(1).take(4).enumerate().map(|(i, a)| {
            g.rise(6. + i as f32, div().w(px(104.)))
                .child(
                    div()
                        .relative()
                        .child(g.cover(a.thumbnail.as_deref(), 104., px(10.)))
                        .child(div().absolute().top(px(-8.)).left(px(-8.)).child(g.place(i + 2))),
                )
                .child(
                    div()
                        .mt_2()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(a.title.clone()),
                )
        });
        let words = div()
            .child(g.kicker(0., t("recap.album_kicker")))
            .child(g.lead(1., t("recap.album_lead")).mt_5())
            .child(g.title(3., top.title.clone()).mt_2())
            .child(g.lead(4., top.artist.clone()).mt_3())
            .child(g.plate(5., listened(top.secs)).mt_4())
            .child(div().mt(px(36.)).flex().flex_wrap().gap_4().children(rest));
        g.pair(g.hero(top.thumbnail.as_deref(), false, None), words)
    }

    fn clock(&self, g: Stage, s: &Stats) -> Div {
        const LINES: [[&str; 3]; 4] = [
            ["recap.persona_line.morning", "recap.share_line.morning", "recap.part_songs.morning"],
            [
                "recap.persona_line.afternoon",
                "recap.share_line.afternoon",
                "recap.part_songs.afternoon",
            ],
            ["recap.persona_line.evening", "recap.share_line.evening", "recap.part_songs.evening"],
            ["recap.persona_line.night", "recap.share_line.night", "recap.part_songs.night"],
        ];
        let hours = year::by_hour(&s.hours);
        let peak = (0..24).fold(0, |a, b| if hours[b] > hours[a] { b } else { a });
        let parts = dayparts(&s.hours);
        let share = percent(parts[self.part] as f64 / parts.iter().sum::<i64>().max(1) as f64);
        let [persona, line, songs] = LINES[self.part];
        let day = busiest(&s.hours)
            .map(|(d, _)| tf("recap.weekday_line", &[("day", &self.dates.weekday(d, true))]));
        // Two columns of words: they share the room evenly.
        let room = if g.wide { g.col + g.art } else { g.col };
        let g = Stage { col: if g.wide { room * 0.52 } else { room }, ..g };
        let list = div()
            .w(px(if g.wide { room - g.col } else { room }))
            .flex_none()
            .child(g.label(3., t(songs)).mb_4())
            .child(g.songs(4., &self.part_songs, None, 64.));
        let title = t(PARTS[self.part].persona);
        let words = div()
            .child(g.kicker(0., t("stats.when")))
            .child(g.title(1., title).mt_5())
            .child(
                g.rise(2., div().mt_3().text_2xl())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(persona)),
            )
            .child(
                g.rise(3., div().mt_8().flex().items_baseline().flex_wrap().gap_3())
                    .child(
                        div()
                            .text_size(px(72.))
                            .line_height(px(76.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(g.p.pop)
                            .child(self.dates.hour(peak as u32)),
                    )
                    .child(div().font_weight(FontWeight::BOLD).child(t("recap.peak_hour"))),
            )
            .child(g.lead(5., tf(line, &[("percent", &share)])).mt_5())
            .children(day.map(|line| g.lead(6., line).mt_1()));
        if self.part_songs.is_empty() {
            return g.middle(words);
        }
        // The words lead here; the songs stand where the other slides have their words.
        div()
            .w_full()
            .min_h(px(g.vh))
            .px(px(SIDE))
            .py(px(HEAD))
            .flex()
            .items_center()
            .justify_center()
            .when(!g.wide, |d| d.flex_col())
            .gap(px(GAP * 0.75))
            .child(words.w(px(g.col)).flex_none())
            .child(list)
    }

    fn listener(&self, g: Stage, s: &Stats) -> Div {
        let kind = self.kind(s);
        let artist = s.top_artists.first();
        let song = s.top_songs.first();
        let share = artist.map_or(0., |a| a.secs as f64 / s.secs.max(1) as f64);
        let line = tf(
            kind_key(kind, 1),
            &[
                ("artist", artist.map_or("", |a| &a.name)),
                ("percent", &percent(share)),
                ("song", song.map_or("", |s| &s.song.title)),
                ("plays", &plays(song.map_or(0, |s| s.plays))),
                ("songs", &grouped(s.songs)),
                ("artists", &grouped(s.artists)),
            ],
        );
        let all = year::KINDS.iter().enumerate().map(|(i, k)| {
            let on = *k == kind;
            g.rise(6. + i as f32, div())
                .rounded_full()
                .border_2()
                .border_color(g.p.ink)
                .px_4()
                .py_1()
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .when(on, |d| d.bg(g.p.ink).text_color(g.p.bg))
                .child(t(kind_key(*k, 0)))
        });
        let words = div()
            .child(g.kicker(0., t("recap.type_kicker")))
            .child(
                g.rise(2., div().mt_5().text_2xl())
                    .font_weight(FontWeight::BOLD)
                    .child(t(kind_key(kind, 2))),
            )
            .child(g.plate(4., line).mt_5())
            .child(g.label(5., t("recap.type_all")).mt_8())
            .child(div().mt_3().flex().flex_wrap().gap_2().children(all));
        let name = t(kind_key(kind, 0));
        let size = g.art * if name.chars().count() > 12 { 0.095 } else { 0.12 };
        let badge = g.rise(1., div().flex_none()).child(g.sticker(name, g.art, size));
        g.pair(badge, words)
    }

    fn outro(&self, g: Stage, s: &Stats, cx: &mut Context<Self>) -> Div {
        let tall = (g.vh * 0.72).min(620.).min(g.art * 1.6);
        let card = div()
            .h(px(tall))
            .w(px(tall * 9. / 16.))
            .rounded(px(18.))
            .bg(g.p.pop)
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center();
        let card = match &self.share {
            Share::Ready(pic) => card
                .child(img(pic.clone()).size_full().rounded(px(18.)).object_fit(ObjectFit::Cover)),
            _ => card.child(icon("LogoMark").size(px(64.)).text_color(g.p.pop_ink.opacity(0.4))),
        };
        let ready = matches!(self.share, Share::Ready(_));
        let songs: Vec<SongItem> = s.top_songs.iter().map(|s| s.song.clone()).collect();
        let name = tf("recap.playlist_name", &[("year", &self.year.to_string())]);
        let (list, play, called) = (songs.clone(), songs, name);
        let words = div()
            .child(g.kicker(0., tf("recap.outro_kicker", &[("year", &self.year.to_string())])))
            .child(g.title(2., t("recap.outro_title")).mt_5())
            .child(g.lead(3., t("recap.outro_body")).mt_4().max_w(px(460.)))
            .child(
                g.rise(4., div().mt_8().flex().flex_wrap().gap_3())
                    .when(!ready, |d| d.opacity(0.5))
                    .child(
                        g.pill("recap-save", "Download04Icon", t("recap.save_image"), true)
                            .on_click(cx.listener(|this, _, _, cx| this.save_card(cx))),
                    )
                    .child(
                        g.pill("recap-copy", "Copy01Icon", t("recap.copy_image"), false)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_card(cx))),
                    ),
            )
            .child(
                g.rise(5., div().mt_3().flex().flex_wrap().gap_3())
                    .child(
                        g.pill("recap-list", "PlayListAddIcon", t("recap.save_playlist"), false)
                            .on_click(move |_, window, cx| {
                                playlists::open_new(list.clone(), false, window, cx)
                            }),
                    )
                    .child(g.pill("recap-play", "PlayIcon", t("recap.play_top"), false).on_click(
                        move |_, _, cx| {
                            close(cx);
                            let src = (play.clone(), None, called.clone(), None);
                            play_source(src, Some(0), false, None, cx);
                        },
                    )),
            )
            .child(g.rise(6., div().mt_3().flex()).child(
                g.pill("recap-again", "RepeatIcon", t("recap.again"), false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.picked = None;
                        this.go(0, cx);
                    },
                )),
            ));
        g.pair(g.rise(1., div().flex_none()).shadow_2xl().child(card), words)
    }
}
