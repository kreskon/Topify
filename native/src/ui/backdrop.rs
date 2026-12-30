//! The ground under the plates: the playing cover, blurred until only its fields of colour are
//! left, over the whole window. GPUI cannot blur what lies under an element, so the picture is
//! baked blurred and the plates over it are see-through. It is baked once a song, off the render,
//! and drawn stretched: a frame of it costs one picture.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    canvas, div, prelude::*, Context, Entity, Hsla, IntoElement, Pixels, Point, RenderImage, Rgba,
    Task, Window,
};
use gpui_component::ActiveTheme as _;
use image::imageops::FilterType;

use super::widgets::cover_src;
use super::{motion, room, Panels};
use crate::model::Playback;

/// Off unless Settings turned it on: the window is neutral, the covers' colours stay in the pages.
pub(super) const KEY: &str = "native_backdrop";
const FADE: Duration = Duration::from_millis(700);
/// The baked picture's sides.
const W: usize = 96;
const H: usize = 60;

/// One song's light: the picture, and its colours for [`at`].
struct Light {
    art: Arc<RenderImage>,
    px: Vec<[f32; 3]>,
}

#[derive(Default)]
struct Shown {
    now: Option<Arc<Light>>,
    before: Option<Arc<Light>>,
    since: Option<Instant>,
}

thread_local! {
    /// What the window shows, for the plates' corners (`frame::corners`), which are cut in it.
    static SHOWN: RefCell<Shown> = RefCell::default();
}

/// How far the new light has come in, 0..1.
fn come(s: &Shown) -> f32 {
    s.since.map_or(1., |at| (at.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.))
}

/// A cover's light is up, or on its way.
pub(super) fn lit() -> bool {
    SHOWN.with_borrow(|s| s.now.is_some())
}

/// One light is giving way to the next.
pub(super) fn fading() -> bool {
    SHOWN.with_borrow(|s| come(s) < 1.)
}

/// The ground with no light on it.
pub(super) fn ground(cx: &gpui::App) -> Hsla {
    let theme = cx.theme();
    if crate::theme::extra(cx).material {
        theme.sidebar
    } else if theme.is_dark() {
        theme.background.blend(gpui::black().opacity(0.55))
    } else {
        theme.background.blend(theme.foreground.opacity(0.055))
    }
}

/// The ground's colour at a point of the window.
pub(super) fn at(p: Point<Pixels>, window: &Window, cx: &gpui::App) -> Hsla {
    let size = crate::ui::page_size(window);
    let cell = |v: f32, n: usize| ((v.clamp(0., 1.) * n as f32) as usize).min(n - 1);
    let i = cell(p.y / size.height, H) * W + cell(p.x / size.width, W);
    let flat: Rgba = ground(cx).into();
    let flat = [flat.r, flat.g, flat.b];
    let of = |l: &Option<Arc<Light>>| l.as_ref().map_or(flat, |l| l.px[i]);
    let [r, g, b] = SHOWN.with_borrow(|s| {
        let (from, to, t) = (of(&s.before), of(&s.now), come(s));
        [0, 1, 2].map(|c| from[c] + (to[c] - from[c]) * t)
    });
    Rgba { r, g, b, a: 1. }.into()
}

pub(super) struct Backdrop {
    playback: Entity<Playback>,
    panels: Entity<Panels>,
    song: Option<String>,
    /// What the light up is for, and what is being baked.
    key: u64,
    baking: Option<(u64, Task<()>)>,
    /// Pictures the fade is done with, dropped from the GPU a song later.
    spent: Vec<Arc<RenderImage>>,
}

impl Backdrop {
    pub(super) fn new(
        playback: Entity<Playback>,
        panels: Entity<Panels>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&playback, |this: &mut Self, pb, cx| {
            let song = pb.read(cx).now.as_ref().map(|s| s.video_id.clone());
            if song != this.song {
                this.song = song;
                cx.notify();
            }
        })
        .detach();
        cx.observe(&panels, |_, _, cx| cx.notify()).detach();
        Backdrop { playback, panels, song: None, key: 0, baking: None, spent: Vec::new() }
    }

    fn show(
        &mut self,
        key: u64,
        light: Option<Light>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.key = key;
        self.baking = None;
        while self.spent.len() > 1 {
            let _ = window.drop_image(self.spent.remove(0));
        }
        let was = lit();
        SHOWN.with_borrow_mut(|s| {
            let last = s.before.take();
            self.spent.extend(last.map(|l| l.art.clone()));
            s.before = s.now.take();
            s.now = light.map(Arc::new);
            s.since = Some(Instant::now());
        });
        // The plates are see-through only over a light, and their corners fade with it.
        if was != lit() {
            window.refresh();
        }
        cx.notify();
    }
}

impl Render for Backdrop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let flat = ground(cx);
        let dark = cx.theme().is_dark();
        let on = self.panels.read(cx).backdrop && !crate::theme::extra(cx).material;
        let song = self.playback.read(cx).now.clone().filter(|_| on);
        let back = flat.to_rgb();
        let id = song.as_ref().map(|s| (&s.video_id, &s.thumbnail));
        let key = motion::hash((id, dark, [back.r, back.g, back.b].map(f32::to_bits)));
        if key != self.key && self.baking.as_ref().is_none_or(|(k, _)| *k != key) {
            // The bar's own cover, so it costs no request. Still loading: this draws again.
            let cover = match &song {
                Some(s) => motion::resolve(&cover_src(s, 120), window, cx),
                None => Some(None),
            };
            if let Some(cover) = cover {
                let job = cx.background_spawn(async move { bake(cover.as_deref()?, back, dark) });
                let task = cx.spawn_in(window, async move |this, cx| {
                    let light = job.await;
                    let _ =
                        this.update_in(cx, |this, window, cx| this.show(key, light, window, cx));
                });
                self.baking = Some((key, task));
            }
        }
        if fading() {
            window.request_animation_frame();
        }
        let (now, before, t) = SHOWN.with_borrow(|s| (s.now.clone(), s.before.clone(), come(s)));
        let layer = |light: Arc<Light>, o: f32| {
            div().absolute().inset_0().opacity(o).child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| room::stretch(window, b, b, light.art.clone()),
                )
                .size_full(),
            )
        };
        div()
            .size_full()
            .relative()
            .bg(flat)
            .when_some(before.filter(|_| t < 1.), |d, l| {
                // Over the last light the next fades in; with none to come, this one fades out.
                d.child(layer(l, if now.is_some() { 1. } else { 1. - t }))
            })
            .when_some(now, |d, l| d.child(layer(l, t)))
    }
}

/// A cover's light over `back`. The blur averages colour away, so it is put back; how bright it
/// may get is capped, since the bar's and the title bar's words stand right on it.
fn bake(cover: &RenderImage, back: Rgba, dark: bool) -> Option<Light> {
    const N: usize = 64;
    let small =
        image::imageops::resize(&room::rgba(cover)?, N as u32, N as u32, FilterType::Triangle);
    // A cover mostly black would light nothing: its own colour glows through where it is dark.
    let own = room::cover_colour(cover).unwrap_or([0.; 3]);
    let mut src = room::floats(&small);
    room::blur(&mut src, N, 6);
    let back = [back.r, back.g, back.b];
    let px: Vec<[f32; 3]> = (0..W * H)
        .map(|i| {
            let u = ((i % W) as f32 + 0.5) / W as f32;
            let v = ((i / W) as f32 + 0.5) / H as f32;
            // `object-fit: cover`: the picture's middle band, as wide as the window.
            let v = 0.5 + (v - 0.5) * H as f32 / W as f32;
            let c = room::sample(&src, N, u * N as f32 - 0.5, v * N as f32 - 0.5);
            let c = c.map(|c| c / 255.);
            let glow = 0.4 * (1. - luma(c) / 0.35).clamp(0., 1.);
            tone([0, 1, 2].map(|i| c[i] + own[i] * glow), back, dark)
        })
        .collect();
    let art = room::render(W as u32, H as u32, |i| {
        let [r, g, b] = px[i];
        [r * 255., g * 255., b * 255., 255.]
    });
    Some(Light { art, px })
}

/// The most a dark ground's luma may be, and the least a light one's.
const DARK_MAX: f32 = 0.27;
const LIGHT_MIN: f32 = 0.8;

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn tone(c: [f32; 3], back: [f32; 3], dark: bool) -> [f32; 3] {
    let y = luma(c);
    let rich = c.map(|v| (y + (v - y) * 1.6).clamp(0., 1.));
    let mut c = [0, 1, 2].map(|i| back[i] + (rich[i] - back[i]) * if dark { 0.85 } else { 0.5 });
    let y = luma(c);
    if dark && y > DARK_MAX {
        c = c.map(|v| v * DARK_MAX / y);
    } else if !dark && y < LIGHT_MIN {
        let t = (LIGHT_MIN - y) / (1. - y);
        c = c.map(|v| v + (1. - v) * t);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_never_gets_in_the_way_of_the_words_on_it() {
        for c in [[1., 1., 1.], [1., 0.9, 0.], [0., 1., 1.], [0., 0., 0.], [0.9, 0.1, 0.2]] {
            assert!(luma(tone(c, [0.03; 3], true)) <= DARK_MAX + 1e-3, "{c:?}");
            assert!(luma(tone(c, [0.96; 3], false)) >= LIGHT_MIN - 1e-3, "{c:?}");
        }
    }
}
