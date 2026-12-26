//! The Recap: one calendar year of the plays the stats page counts, told as slides over the whole
//! app below the titlebar, with a card to share at the end. Offered in December and January, by the
//! stats page's banner and once on Home (`offer.rs`). Every number is the stats page's own, so the
//! two never disagree; the only network is the top artists' photos, the covers and the soundtrack.
//!
//! Each slide is a field of its own colour with its own ink, not the theme's, and every colour here
//! is set together with the text that sits on it. Nothing repaints at rest: all motion is an
//! entrance that ends, and none of it runs under reduced motion.

mod card;
pub(in crate::ui) mod offer;
mod slides;
mod year;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike as _, Local};
use gpui::{
    div, prelude::*, px, rgb, AnyElement, App, Context, Entity, FontWeight, Hsla, Render, Task,
    Window,
};
use innertube::SongItem;
use topify_core::preview::{self, Preview};
use topify_core::state::AppState;
use topify_core::stats::{self, Stats, TopArtist, TopSong};

use super::super::widgets::{icon, icon_button};
use super::super::{devices, motion, nav, toast, together};
use super::{busiest, dayparts, fetch, Dates};
use crate::i18n::{t, tf};

/// The last year whose Recap Home offered, or that was opened from anywhere.
pub(in crate::ui) const SEEN_KEY: &str = "native_recap_seen";
/// Songs asked for: a few for the slides and the card, all of them for the playlist.
const SONGS: usize = 50;
/// The titlebar stays over the story: it has the window's buttons.
pub(in crate::ui) const TOP: f32 = crate::ui::frame::TOP_H;
/// A beat after a slide lands, so flicking through doesn't start a song per slide.
const SETTLE: Duration = Duration::from_millis(400);
/// A slide's colour turns over this long; its pieces are all in by `ENTRANCE`.
const TURN: f32 = 0.45;
const ENTRANCE: f32 = 1.6;
const CONFETTI: f32 = 2.8;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Slide {
    Intro,
    First,
    Time,
    Guess,
    Song,
    Artist,
    Album,
    Clock,
    Kind,
    Outro,
}

/// A slide's field and ink, and the loud colour on top of it with its own ink.
#[derive(Clone, Copy)]
struct Paint {
    bg: Hsla,
    ink: Hsla,
    pop: Hsla,
    pop_ink: Hsla,
}

const INK: u32 = 0x0D0B14;
const CREAM: u32 = 0xFFF6EA;
const PINK: u32 = 0xFF54A5;
const LEMON: u32 = 0xFFE14D;
const VIOLET: u32 = 0x5B2EFF;
const RED: u32 = 0xF21B3F;

fn paint(slide: Slide, part: usize) -> Paint {
    let (bg, ink, pop, pop_ink) = match slide {
        Slide::Intro => (PINK, INK, INK, PINK),
        Slide::First => (VIOLET, CREAM, LEMON, INK),
        Slide::Time => (0xFF7A1A, INK, INK, 0xFF7A1A),
        Slide::Guess => (INK, CREAM, PINK, INK),
        Slide::Song => (0xC8102E, CREAM, LEMON, INK),
        Slide::Artist => (0x1F5BE0, CREAM, LEMON, INK),
        Slide::Album => (LEMON, INK, RED, CREAM),
        // The clock wears the sky of the part of the day it found.
        Slide::Clock => match part {
            0 => (0xFFB38A, 0x2A0E00, RED, CREAM),
            1 => (0x7CD4FF, 0x06213A, RED, CREAM),
            2 => (0xB83A2A, CREAM, LEMON, INK),
            _ => (0x0B1030, 0xEAF0FF, LEMON, INK),
        },
        Slide::Kind => (PINK, INK, VIOLET, CREAM),
        Slide::Outro => (INK, CREAM, PINK, INK),
    };
    let c = |v: u32| Hsla::from(rgb(v));
    Paint { bg: c(bg), ink: c(ink), pop: c(pop), pop_ink: c(pop_ink) }
}

/// The corners of a starburst of `points` spikes in the unit circle, the inner ones at `inner`.
fn star(points: usize, inner: f32) -> impl Iterator<Item = (f32, f32)> {
    (0..points * 2).map(move |i| {
        let r = if i % 2 == 1 { inner } else { 1. };
        let a = (i as f32 / points as f32 - 0.5) * std::f32::consts::PI;
        (a.cos() * r, a.sin() * r)
    })
}

/// The share card, drawn once when the last slide first comes up.
enum Share {
    No,
    Drawing,
    Ready(Arc<gpui::Image>),
    Failed,
}

pub(in crate::ui) struct Recap {
    state: Arc<AppState>,
    dates: Dates,
    year: i32,
    window: (i64, i64),
    stats: Option<Stats>,
    slides: Vec<Slide>,
    index: usize,
    /// The slide before, whose colour this one's turns from, and when this one came up.
    from: usize,
    since: Instant,
    /// The part of the day with the most listening, and its songs.
    part: usize,
    part_songs: Vec<TopSong>,
    song_days: Vec<(String, i64)>,
    /// Artist photos by channel.
    photos: HashMap<String, String>,
    /// The guessing game: the top three in an order fixed for this opening, and the pick.
    order: [usize; 3],
    picked: Option<(usize, Instant)>,
    share: Share,
    // --- The soundtrack: a player of its own, so the queue, the stats and the scrobbles never see
    // it. What was playing is paused for it and resumed after.
    preview: Arc<Preview>,
    sound: bool,
    previewing: Option<String>,
    paused_main: bool,
    was_playing: bool,
    settle: Option<Task<()>>,
}

/// Open the Recap over the page.
pub(in crate::ui) fn open(cx: &mut App) {
    let ui = cx.global::<nav::Ui>();
    let (state, panels) = (ui.state.clone(), ui.panels.clone());
    if panels.read(cx).recap.is_some() {
        return;
    }
    let view = cx.new(|cx| Recap::new(state, cx));
    panels.update(cx, |p, cx| {
        p.recap = Some(view);
        cx.notify();
    });
}

pub(in crate::ui) fn close(cx: &mut App) {
    cx.global::<nav::Ui>().panels.clone().update(cx, |p, cx| {
        if p.recap.take().is_some() {
            cx.notify();
        }
    });
}

/// The year to offer now, if it is the season.
pub(in crate::ui) fn season() -> Option<i32> {
    year::season(Local::now().date_naive())
}

fn count(st: &AppState, (since, until): (i64, i64), songs: usize) -> Stats {
    let now = Local::now().timestamp().min(until);
    let mut s = stats::shape(st.db.listening(since, now), false, songs);
    for row in &mut s.top_songs {
        row.song = topify_core::pages::shed_queue_context(std::mem::take(&mut row.song));
    }
    s
}

/// Pausing for the soundtrack would pause a room, or the device this one controls.
fn can_play(cx: &App) -> bool {
    !together::model(cx).read(cx).in_room() && !devices::model(cx).read(cx).remote()
}

impl Recap {
    fn new(state: Arc<AppState>, cx: &mut Context<Self>) -> Self {
        // Opened out of season it tells the year so far.
        let year = season().unwrap_or_else(|| Local::now().year());
        state.db.set_setting(SEEN_KEY, &year.to_string());
        let lang = crate::i18n::current(state.db.get_setting("locale").as_deref());
        let playback = cx.global::<nav::Ui>().playback.clone();
        // Someone started the main player again (Space, a media key): their music wins.
        cx.observe(&playback, |this, pb, cx| {
            let playing = pb.read(cx).playing;
            if playing && !this.was_playing && this.previewing.is_some() {
                this.paused_main = false;
                this.sound = false;
                this.stop_sound();
                cx.notify();
            }
            this.was_playing = playing;
        })
        .detach();
        let (room, link) = (together::model(cx), devices::model(cx));
        cx.observe(&room, |this, _, cx| this.check_room(cx)).detach();
        cx.observe(&link, |this, _, cx| this.check_room(cx)).detach();
        cx.on_release(|this, _| this.stop_sound()).detach();
        let seed = Instant::now().elapsed().subsec_nanos() as usize
            + Local::now().timestamp_subsec_micros() as usize;
        let window = year::window(year);
        let st = state.clone();
        fetch(cx, async move { count(&st, window, SONGS) }, |this: &mut Self, s, cx| {
            this.told(s, cx)
        });
        Recap {
            state,
            dates: Dates::new(lang),
            year,
            window,
            stats: None,
            slides: Vec::new(),
            index: 0,
            from: 0,
            since: Instant::now(),
            part: 3,
            part_songs: Vec::new(),
            song_days: Vec::new(),
            photos: HashMap::new(),
            order: [[0, 1, 2], [1, 0, 2], [2, 1, 0], [1, 2, 0], [2, 0, 1], [0, 2, 1]][seed % 6],
            picked: None,
            share: Share::No,
            preview: Arc::default(),
            sound: can_play(cx),
            previewing: None,
            paused_main: false,
            was_playing: playback.read(cx).playing,
            settle: None,
        }
    }

    /// The numbers landed: which slides have something to say, and what they still need.
    fn told(&mut self, s: Stats, cx: &mut Context<Self>) {
        let has = [
            (Slide::Intro, true),
            (Slide::First, s.first_song.is_some()),
            (Slide::Time, true),
            (Slide::Guess, s.top_songs.len() >= 3),
            (Slide::Song, !s.top_songs.is_empty()),
            (Slide::Artist, !s.top_artists.is_empty()),
            (Slide::Album, !s.top_albums.is_empty()),
            (Slide::Clock, busiest(&s.hours).is_some()),
            (Slide::Kind, s.songs > 0),
            (Slide::Outro, true),
        ];
        self.slides = match s.plays {
            0 => Vec::new(),
            _ => has.into_iter().filter(|(_, ok)| *ok).map(|(slide, _)| slide).collect(),
        };
        let parts = dayparts(&s.hours);
        self.part = (0..4).fold(0, |a, b| if parts[b] > parts[a] { b } else { a });
        let (since, until) = self.window;
        let p = &super::PARTS[self.part];
        let (st, from, to) = (self.state.clone(), i64::from(p.from), i64::from(p.to));
        let top = s.top_songs.first().map(|s| s.song.video_id.clone()).unwrap_or_default();
        let job = async move {
            let songs = stats::hour_songs(st.db.hour_songs(since, until, from, to), 5);
            (songs, st.db.song_days(&top, since, until))
        };
        fetch(cx, job, |this, (songs, days), cx| {
            this.part_songs = songs;
            this.song_days = days;
            cx.notify();
        });
        // Artist photos only live on their pages: five at most.
        let ids = s.top_artists.iter().take(5).filter_map(|a| a.id.clone());
        for id in ids.filter(|id| id.starts_with("UC")).collect::<Vec<_>>() {
            let (st, key) = (self.state.clone(), id.clone());
            let job = async move {
                let client = topify_core::pages::metadata_client(&st).ok()?;
                let page = st.it.artist(client, &key).await.ok()?;
                page.avatar.or(page.thumbnail)
            };
            fetch(cx, job, move |this, src, cx| {
                if let Some(src) = src {
                    this.photos.insert(id, src);
                    cx.notify();
                }
            });
        }
        self.stats = Some(s);
        self.since = Instant::now();
        self.settle_sound(cx);
        cx.notify();
    }

    fn slide(&self) -> Option<Slide> {
        self.slides.get(self.index).copied()
    }

    /// `by` slides on (or back). Both ends hold.
    pub(in crate::ui) fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.go(self.index.saturating_add_signed(by), cx);
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        let to = to.min(self.slides.len().saturating_sub(1));
        if to == self.index {
            return;
        }
        self.from = self.index;
        self.index = to;
        self.since = Instant::now();
        self.settle_sound(cx);
        if self.slide() == Some(Slide::Outro) && matches!(self.share, Share::No) {
            self.draw_card(cx);
        }
        cx.notify();
    }

    // --- The soundtrack -------------------------------------------------------------------------

    /// The song the slide plays; None keeps the one already playing. The guessing game keeps the
    /// last one, so it never gives the answer away.
    fn soundtrack(&self) -> Option<&SongItem> {
        let s = self.stats.as_ref()?;
        let top = |i: usize| s.top_songs.get(i).map(|s| &s.song);
        match self.slide()? {
            Slide::Intro | Slide::First => s.first_song.as_ref().map(|f| &f.song).or(top(1)),
            Slide::Song | Slide::Outro => top(0),
            Slide::Artist => {
                let a = s.top_artists.first()?;
                s.top_songs.iter().map(|s| &s.song).find(|s| by_artist(s, a))
            }
            Slide::Album => {
                let id = &s.top_albums.first()?.id;
                s.top_songs.iter().map(|s| &s.song).find(|s| s.album_id.as_ref() == Some(id))
            }
            Slide::Clock => self.part_songs.first().map(|s| &s.song),
            Slide::Time | Slide::Guess | Slide::Kind => None,
        }
    }

    fn settle_sound(&mut self, cx: &mut Context<Self>) {
        self.settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| this.start_sound(cx));
        }));
    }

    fn start_sound(&mut self, cx: &mut Context<Self>) {
        let Some(song) = self.soundtrack().cloned().filter(|_| self.sound && can_play(cx)) else {
            return;
        };
        if self.previewing.as_ref() == Some(&song.video_id) {
            return;
        }
        self.previewing = Some(song.video_id.clone());
        let pause = !self.paused_main && self.was_playing;
        self.paused_main |= pause;
        let (st, pv, id) = (self.state.clone(), self.preview.clone(), song.video_id.clone());
        let duration = song.duration.clone();
        let upload = song.is_upload;
        let job = async move {
            if pause {
                st.pause().await;
            }
            let (len, at) = (duration.as_deref(), duration.as_deref());
            let (len, at) = (year::length_of(len), year::preview_at(at));
            preview::preview_play(&st, &pv, id, upload, len, at).await
        };
        let id = song.video_id;
        fetch(cx, job, move |this, played, cx| {
            if let Err(e) = played {
                tracing::warn!("recap soundtrack: {e}");
                // Nothing plays in its place, so give the paused music back.
                if this.previewing.as_ref() == Some(&id) {
                    this.stop_sound();
                    cx.notify();
                }
            }
        });
    }

    fn stop_sound(&mut self) {
        self.settle = None;
        self.previewing = None;
        let resume = std::mem::take(&mut self.paused_main);
        let (st, pv) = (self.state.clone(), self.preview.clone());
        topify_core::rt::spawn(async move {
            preview::preview_stop(&pv);
            if resume {
                st.resume_or_toggle().await;
            }
        });
    }

    fn toggle_sound(&mut self, cx: &mut Context<Self>) {
        self.sound = !self.sound;
        if self.sound {
            self.start_sound(cx);
        } else {
            self.stop_sound();
        }
        cx.notify();
    }

    /// A room joined or a device linked while this is open stops the soundtrack.
    fn check_room(&mut self, cx: &mut Context<Self>) {
        if self.sound && !can_play(cx) {
            self.sound = false;
            // Their player is no longer only ours to start again.
            self.paused_main = false;
            self.stop_sound();
        }
        cx.notify();
    }

    // --- The share card -------------------------------------------------------------------------

    fn draw_card(&mut self, cx: &mut Context<Self>) {
        let Some(s) = &self.stats else { return };
        self.share = Share::Drawing;
        let top = s.top_songs.first().map(|s| s.song.clone()).unwrap_or_default();
        let song = |s: &TopSong| s.song.title.clone();
        let mut card = card::Card {
            heading: tf("recap.title", &[("year", &self.year.to_string())]),
            minutes: grouped(minutes(s)),
            minutes_label: t("recap.card_minutes"),
            song_label: t("recap.card_song"),
            title: top.title,
            artist: top.artists,
            cover: None,
            columns: [
                (
                    t("stats.top_artists"),
                    s.top_artists.iter().take(5).map(|a| a.name.clone()).collect(),
                ),
                (t("stats.top_songs"), s.top_songs.iter().take(5).map(song).collect()),
            ],
            badge: t(kind_key(self.kind(s), 0)),
        };
        let job = async move {
            card.cover = picture(top.thumbnail).await;
            topify_core::rt::spawn_blocking(move || card::draw(&card))
                .await
                .map_err(|e| e.to_string())?
        };
        fetch(cx, job, |this, drawn: Result<Vec<u8>, String>, cx| {
            this.share = match drawn {
                Ok(png) => {
                    Share::Ready(Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)))
                }
                Err(e) => {
                    tracing::error!("recap card: {e}");
                    Share::Failed
                }
            };
            cx.notify();
        });
    }

    fn save_card(&mut self, cx: &mut Context<Self>) {
        let Share::Ready(pic) = &self.share else { return };
        let bytes = pic.bytes().to_vec();
        let dir = dirs::picture_dir().or_else(dirs::home_dir).unwrap_or_default();
        let name = format!("topify-recap-{}.png", self.year);
        let target = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = target.await else { return };
            cx.update(|cx| match std::fs::write(&path, bytes) {
                Ok(()) => toast::success(cx, t("recap.saved")),
                Err(e) => toast::error(cx, e.to_string()),
            });
        })
        .detach();
    }

    fn copy_card(&mut self, cx: &mut Context<Self>) {
        if let Share::Ready(pic) = &self.share {
            cx.write_to_clipboard(gpui::ClipboardItem::new_image(pic));
            toast::success(cx, t("recap.copied"));
        }
    }

    // --- Numbers --------------------------------------------------------------------------------

    fn kind(&self, s: &Stats) -> year::Kind {
        let artist = s.top_artists.first().map_or(0, |a| a.secs);
        year::kind(s.secs, s.plays, s.songs, artist, s.top_songs.first().map_or(0, |t| t.plays))
    }

    /// Days the year has had so far, from where counting started.
    fn day_count(&self, s: &Stats) -> i64 {
        let day = |secs: i64| {
            chrono::TimeZone::timestamp_opt(&Local, secs, 0).single().map(|d| d.date_naive())
        };
        let from = day(self.window.0.max(s.first_at.unwrap_or(0)));
        let to = day((self.window.1 - 1).min(Local::now().timestamp()));
        from.zip(to).map_or(0, |(a, b)| (b - a).num_days() + 1)
    }
}

/// `a` sings `s`: by channel where the song links one, else by the whole credit. A name inside
/// another ("Phoenix" in "Phoenix Rising") is not a match.
fn by_artist(s: &SongItem, a: &TopArtist) -> bool {
    let mut linked = s.artist_runs.iter().filter(|r| r.id.is_some()).peekable();
    if a.id.is_some() && linked.peek().is_some() {
        return linked.any(|r| r.id == a.id);
    }
    let name = a.name.to_lowercase();
    s.artists.to_lowercase() == name
        || s.artist_runs.iter().any(|r| r.text.trim().to_lowercase() == name)
}

/// The bytes of a cover, from the network or this disk. None when there is none to be had.
async fn picture(src: Option<String>) -> Option<Vec<u8>> {
    let src = src?;
    if !src.starts_with("https:") {
        return std::fs::read(src).ok();
    }
    let url = super::super::widgets::thumb(&src, 544);
    let resp = topify_core::http::client().get(url).send().await.ok()?;
    Some(resp.error_for_status().ok()?.bytes().await.ok()?.to_vec())
}

fn minutes(s: &Stats) -> i64 {
    (s.secs as f64 / 60.).round() as i64
}

/// "18 572": thousands apart, with a space no line breaks at, which every language reads.
fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    digits.chars().enumerate().fold(String::new(), |mut out, (i, c)| {
        if i > 0 && (len - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
        out
    })
}

/// A listener type's name (0), its line (1) or its meaning (2).
fn kind_key(kind: year::Kind, what: usize) -> &'static str {
    use year::Kind::*;
    let keys = match kind {
        Loyalist => [
            "recap.types.loyalist.name",
            "recap.types.loyalist.line",
            "recap.types.loyalist.meaning",
        ],
        Replayer => [
            "recap.types.replayer.name",
            "recap.types.replayer.line",
            "recap.types.replayer.meaning",
        ],
        Explorer => [
            "recap.types.explorer.name",
            "recap.types.explorer.line",
            "recap.types.explorer.meaning",
        ],
        Curator => {
            ["recap.types.curator.name", "recap.types.curator.line", "recap.types.curator.meaning"]
        }
    };
    keys[what]
}

impl Render for Recap {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let still = motion::still(cx);
        let age = if still { 60. } else { self.since.elapsed().as_secs_f32() };
        let burst = match (self.slide(), self.picked) {
            (Some(Slide::Outro), _) => age,
            (Some(Slide::Guess), Some((_, at))) if !still => at.elapsed().as_secs_f32(),
            _ => 60.,
        };
        if age < ENTRANCE || burst < CONFETTI {
            window.request_animation_frame();
        }
        let at = |i: usize| self.slides.get(i).map_or(Slide::Intro, |s| *s);
        let (was, now) = (paint(at(self.from), self.part), paint(at(self.index), self.part));
        let turn = (age / TURN).min(1.);
        let body = match (&self.stats, self.slide()) {
            (None, _) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(motion::loader(self.since, 48., now.ink, still))
                .into_any_element(),
            (Some(_), None) => self.empty(now),
            (Some(s), Some(slide)) => self.draw(slide, s, now, age, burst, window, cx),
        };
        div()
            .id("recap")
            .size_full()
            .relative()
            .overflow_hidden()
            .occlude()
            .bg(motion::mix(was.bg, now.bg, turn))
            .text_color(now.ink)
            .font_family(crate::theme::heading())
            .child(body)
            .child(self.top(now, cx))
            .children(self.arrows(now, cx))
    }
}

impl Recap {
    fn empty(&self, p: Paint) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .px(px(40.))
            .text_center()
            .child(icon("LogoMark").size(px(64.)).text_color(p.ink))
            .child(div().text_3xl().font_weight(FontWeight::BOLD).child(t("recap.empty_title")))
            .child(
                div()
                    .max_w(px(448.))
                    .text_lg()
                    .opacity(0.8)
                    .child(tf("recap.empty", &[("year", &self.year.to_string())])),
            )
            .into_any_element()
    }

    /// The story's own bar: what this is, a segment per slide, the sound and the way out.
    fn top(&self, p: Paint, cx: &mut Context<Self>) -> impl IntoElement {
        let segments = (0..self.slides.len()).map(|i| {
            let lit = if i <= self.index { 1. } else { 0.25 };
            div()
                .id(("recap-go", i))
                .flex_1()
                .py(px(10.))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.go(i, cx)))
                .child(div().h(px(5.)).rounded_full().bg(p.ink.opacity(lit)))
        });
        let sound = can_play(cx).then(|| {
            let (mark, tip) = match self.sound {
                true => ("VolumeHighIcon", "recap.sound_off"),
                false => ("VolumeMute02Icon", "recap.sound_on"),
            };
            let click = cx.listener(|this, _, _, cx| this.toggle_sound(cx));
            icon_button("recap-sound", mark, 20., t(tip), p.ink, cx, click)
        });
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(56.))
            .px_5()
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(icon("LogoMark").size(px(20.)).text_color(p.ink))
                    .child(tf("recap.title", &[("year", &self.year.to_string())])),
            )
            .child(div().flex_1().min_w_0().flex().gap(px(6.)).children(segments))
            .children(sound)
            .child(icon_button(
                "recap-close",
                "Cancel01Icon",
                20.,
                t("recap.close"),
                p.ink,
                cx,
                |_, _, cx| close(cx),
            ))
    }

    fn arrows(&self, p: Paint, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let last = self.slides.len().saturating_sub(1);
        [(-1isize, "ArrowLeft01Icon", self.index > 0), (1, "ArrowRight01Icon", self.index < last)]
            .into_iter()
            .filter(|(_, _, shown)| *shown)
            .map(|(by, mark, _)| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .map(|d| if by < 0 { d.left(px(16.)) } else { d.right(px(16.)) })
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id(mark)
                            .size(px(44.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(p.ink.opacity(0.1))
                            .hover(move |s| s.bg(p.ink.opacity(0.2)))
                            .on_click(cx.listener(move |this, _, _, cx| this.step(by, cx)))
                            .child(icon(mark).size(px(22.)).text_color(p.ink)),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

/// The open Recap, for the shell and its keys.
pub(in crate::ui) fn showing(cx: &App) -> Option<Entity<Recap>> {
    cx.global::<nav::Ui>().panels.read(cx).recap.clone()
}
