//! The app's motion in one place (native/DECISIONS.md D12, D22). The kit's motion tokens carry the web UI's
//! durations and curves (`theme::apply` sets them) and time the kit's own controls; this module is
//! the app's named transitions on gpui-base's value transitions: hover fades, arrivals (a page, a
//! panel, a cover settling), the cover crossfade, the heart's pop, and eased mouse-wheel scrolling.
//!
//! Transitions behave like CSS ones: retargeted midway, they turn back from where they are. Anything
//! that animates re-renders the view it sits in every frame it runs (D6), so effects stay short.
//! Under the system's reduced motion, movement (slides, zooms, glides) jumps to its end and fades
//! keep their timing.

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui::{
    canvas, div, img, point, prelude::*, px, AnyElement, AnyWindowHandle, App, DispatchPhase, Div,
    ElementId, Entity, ImageSource, ImgResourceLoader, PathBuilder, Pixels, RenderImage,
    ScrollDelta, ScrollEvent, Stateful, TouchPhase, Window,
};
use gpui_base::ElementExt as _;
use gpui_base::{Easing, ReducedMotion, Transition};
use gpui_component::ActiveTheme as _;

/// Tailwind's `transition-colors`: every hover in the web UI.
pub const HOVER: Duration = Duration::from_millis(150);
/// A card's picture zooming inside its frame (the zoom #341 took out of the web UI).
pub const ZOOM: Duration = Duration::from_millis(300);
/// A card lighting under the pointer, and its play mark showing: slower than a row (D69), the web
/// UI's 150 ms read as a flicker on a picture that size.
pub const CARD_HOVER: Duration = Duration::from_millis(320);
/// A card's picture drifting closer, long after its light has settled (D69).
pub const CARD_ZOOM: Duration = Duration::from_millis(700);
/// One cover giving way to the next.
pub const CROSSFADE: Duration = Duration::from_millis(250);
/// The now-playing cover settling in on a new song (`in:scale`, NowPlaying.svelte).
pub const SETTLE: Duration = Duration::from_millis(360);
/// The heart's pop on a like (`heart-pop`, layout.css).
pub const POP: Duration = Duration::from_millis(300);

fn curve(x1: f32, y1: f32, x2: f32, y2: f32) -> Easing {
    Easing::cubic_bezier(x1, y1, x2, y2).expect("a valid curve")
}

/// Tailwind's default `cubic-bezier(0.4, 0, 0.2, 1)`, the hovers' curve.
pub fn hover_curve() -> Easing {
    curve(0.4, 0., 0.2, 1.)
}

/// CSS's `ease`, the cards' curve (D69): gentler at both ends than [`hover_curve`].
pub fn card_curve() -> Easing {
    curve(0.25, 0.1, 0.25, 1.)
}

/// Material You's `cubic-bezier(0.2, 0, 0, 1)`: its corners squeezing, its thumbs growing (D130).
pub fn material_curve() -> Easing {
    curve(0.2, 0., 0., 1.)
}

/// A lyric line lighting up under the pointer (`LyricsView.svelte`: 500 ms on [`line_curve`]).
pub const LINE_HOVER: Duration = Duration::from_millis(500);

/// The lyric lines' `cubic-bezier(0.2, 0.7, 0.3, 1)`.
pub fn line_curve() -> Easing {
    curve(0.2, 0.7, 0.3, 1.)
}

/// Svelte's `cubicOut`: what everything arriving uses.
pub fn enter(cx: &App) -> Easing {
    cx.theme().motion.easing_enter.clone()
}

#[allow(dead_code)] // wired in by the screen passes (bar, now playing, lyrics)
/// The curve for something moving between two places it can rest (layout.css's transforms).
pub fn moving(cx: &App) -> Easing {
    cx.theme().motion.easing_move.clone()
}

#[allow(dead_code)] // wired in by the screen passes (bar, now playing, lyrics)
pub fn fast(cx: &App) -> Duration {
    cx.theme().motion.duration_fast
}
pub fn normal(cx: &App) -> Duration {
    cx.theme().motion.duration_normal
}
pub fn slow(cx: &App) -> Duration {
    cx.theme().motion.duration_slow
}

/// The system asks for reduced motion: movement jumps, fades stay.
pub fn still(cx: &App) -> bool {
    cx.reduce_motion()
}

/// A value's own id under an element's: `key(&row, "zoom")`.
pub fn key(id: impl Into<ElementId>, name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(id.into()), name.into())
}

fn child(id: &ElementId, name: &'static str) -> ElementId {
    key(id.clone(), name)
}

/// `a` turning into `b`: a colour transition. A grey has no hue, so it takes the other's.
pub fn mix(a: gpui::Hsla, b: gpui::Hsla, t: f32) -> gpui::Hsla {
    let t = t.clamp(0., 1.);
    let h = if a.s < 0.01 {
        b.h
    } else if b.s < 0.01 {
        a.h
    } else {
        // The short way round the wheel.
        let d = (b.h - a.h + 1.5).rem_euclid(1.) - 0.5;
        (a.h + d * t).rem_euclid(1.)
    };
    gpui::Hsla { h, s: lerp(a.s, b.s, t), l: lerp(a.l, b.l, t), a: lerp(a.a, b.a, t) }
}

/// 0..1 following `on` over `dur`. `moves`: spatial, so it jumps under reduced motion.
pub fn follow(
    id: impl Into<ElementId>,
    on: bool,
    dur: Duration,
    easing: Easing,
    moves: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let reduced = if moves { ReducedMotion::Finish } else { ReducedMotion::Continue };
    let policy = Transition::new(dur).easing(easing).reduced_motion(reduced);
    gpui_base::transition(id.into(), if on { 1f32 } else { 0. }, policy, window, cx)
}

/// Eased 0..1 since `key` last changed, 1 once done: something arriving (a page opened, content
/// landing over its skeleton, a new cover). The first sample is already done, so nothing plays when
/// a view first shows what it already had.
pub fn arrive(
    id: impl Into<ElementId>,
    key: impl Hash,
    dur: Duration,
    easing: &Easing,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let key = hash(key);
    let st = window.use_keyed_state(id.into(), cx, |_, _| (key, None::<Instant>));
    let (last, mut start) = *st.read(cx);
    let now = Instant::now();
    if last != key {
        start = Some(now);
        st.update(cx, |s, _| *s = (key, start));
    }
    let Some(start) = start else { return 1. };
    let p = now.duration_since(start).as_secs_f32() / dur.as_secs_f32().max(1e-3);
    if p >= 1. {
        st.update(cx, |s, _| s.1 = None);
        return 1.;
    }
    window.request_animation_frame();
    easing.sample(p)
}

pub fn hash(key: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}

/// A pointer over an element, faded: `t` runs 0..1 over [`HOVER`] as it comes and goes.
pub struct Hover {
    #[allow(dead_code)]
    pub on: bool,
    pub t: f32,
    #[allow(dead_code)]
    id: ElementId,
    state: Entity<bool>,
}

impl Hover {
    pub fn new(id: &ElementId, window: &mut Window, cx: &mut App) -> Self {
        let state = window.use_keyed_state(child(id, "hover"), cx, |_, _| false);
        let on = *state.read(cx);
        let t = follow(child(id, "hover-t"), on, HOVER, hover_curve(), false, window, cx);
        Hover { on, t, id: id.clone(), state }
    }

    /// Another value following the same pointer at its own pace (a cover's zoom).
    pub fn follow(
        &self,
        name: &'static str,
        dur: Duration,
        easing: Easing,
        moves: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> f32 {
        follow(child(&self.id, name), self.on, dur, easing, moves, window, cx)
    }

    /// Feed the element's hover into this. Its only `on_hover`: GPUI allows one per element.
    pub fn track(&self, el: Stateful<Div>) -> Stateful<Div> {
        let state = self.state.clone();
        el.on_hover(move |on, _, cx| {
            state.update(cx, |s, cx| {
                if *s != *on {
                    *s = *on;
                    cx.notify();
                }
            })
        })
    }
}

/// An element drawn from its own hover's fade: `build` gets the [`Hover`] and returns the element,
/// having passed the hovered part (the one with `id`) through [`Hover::track`]. Lets a builder that
/// only has `&App` (a card, a row) fade.
#[derive(IntoElement)]
pub struct Hovered {
    id: ElementId,
    build: Box<dyn FnOnce(&Hover, &mut Window, &mut App) -> AnyElement>,
}

pub fn hovered(
    id: impl Into<ElementId>,
    build: impl FnOnce(&Hover, &mut Window, &mut App) -> AnyElement + 'static,
) -> Hovered {
    Hovered { id: id.into(), build: Box::new(build) }
}

impl RenderOnce for Hovered {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hover = Hover::new(&self.id, window, cx);
        (self.build)(&hover, window, cx)
    }
}

/// Visible at `t`, and out of the way of the pointer at 0: something that shows on hover.
pub fn reveal<E: Styled>(el: E, t: f32) -> E {
    if t <= 0. {
        el.invisible()
    } else {
        el.opacity(t)
    }
}

/// A cover, as far as it has loaded: `Some(None)` is "no art" (none given, or it failed).
pub fn resolve(
    src: &Option<ImageSource>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Option<Art>> {
    let got = match src {
        None => return Some(None),
        Some(ImageSource::Resource(gpui::Resource::Uri(u))) => {
            match super::covers::net(u.clone()) {
                ImageSource::Custom(f) => f(window, cx),
                _ => None,
            }
        }
        Some(ImageSource::Resource(r)) => window.use_asset::<ImgResourceLoader>(r, cx),
        Some(ImageSource::Custom(f)) => f(window, cx),
        Some(ImageSource::Render(r)) => Some(Ok(r.clone())),
        Some(ImageSource::Image(_)) => Some(Err(gpui::ImageCacheError::Other(Arc::new(
            anyhow::anyhow!("unsupported cover source"),
        )))),
    };
    got.map(Result::ok)
}

type Art = Arc<RenderImage>;

/// The first of `srcs` (sharpest first) that has loaded, `Some(None)` when none has art (none
/// given, or each failed), `None` while the ones left are still loading.
fn best(srcs: &[Option<ImageSource>], window: &mut Window, cx: &mut App) -> Option<Option<Art>> {
    let mut loading = false;
    for src in srcs {
        match resolve(src, window, cx) {
            Some(Some(art)) => return Some(Some(art)),
            Some(None) => {}
            None => loading = true,
        }
    }
    (!loading).then_some(None)
}

struct Faded {
    key: Option<u64>,
    now: Option<Art>,
    /// What `now` fades in over, while it does: `Some(None)` is the placeholder.
    before: Option<Option<Art>>,
    start: Instant,
    /// The cover asked for had to load: when it lands it fades in, even as the view's first.
    waited: bool,
}

/// A cover that crossfades to the next one over `dur`, starting once the next has loaded, so it
/// never passes through a blank or the placeholder. `key` names the cover (a song id); `srcs` are
/// its sizes, sharpest first: a smaller one already loaded stands in until the sharp one lands.
/// `draw` paints one layer (`None` is the placeholder) and gets how far that layer has arrived,
/// eased 0..1 (1 for a settled cover), for anything that settles with the fade.
#[allow(clippy::too_many_arguments)]
pub fn crossfade(
    id: impl Into<ElementId>,
    key: impl Hash,
    srcs: &[Option<ImageSource>],
    dur: Duration,
    easing: &Easing,
    window: &mut Window,
    cx: &mut App,
    draw: impl Fn(Option<Art>, f32, &App) -> AnyElement,
) -> Div {
    let key = hash(key);
    let st = window.use_keyed_state(id.into(), cx, |_, _| Faded {
        key: None,
        now: None,
        before: None,
        start: Instant::now(),
        waited: false,
    });
    let got = best(srcs, window, cx);
    if st.read(cx).key != Some(key) {
        match got {
            // Still loading: keep what shows; GPUI redraws this view when it lands.
            None => st.update(cx, |s, _| s.waited = true),
            Some(art) => st.update(cx, |s, _| {
                let fade = s.key.is_some() || s.waited;
                let old = std::mem::replace(&mut s.now, art);
                s.before = fade.then_some(old);
                s.key = Some(key);
                s.start = Instant::now();
                s.waited = false;
            }),
        }
    } else if let Some(art) = got {
        // The same cover, sharper (its big size landed) or gone (it failed): swap it in place.
        let same = match (&st.read(cx).now, &art) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            st.update(cx, |s, _| s.now = art);
        }
    }
    let s = st.read(cx);
    let p = s.start.elapsed().as_secs_f32() / dur.as_secs_f32().max(1e-3);
    let t = if s.before.is_none() || p >= 1. { 1. } else { easing.sample(p) };
    let (now, before) = (s.now.clone(), s.before.clone());
    if t >= 1. && before.is_some() {
        st.update(cx, |s, _| s.before = None);
    }
    let mut stack = div().relative();
    match before {
        Some(old) if t < 1. => {
            window.request_animation_frame();
            stack = stack
                .child(draw(old, 1., cx))
                .child(div().absolute().inset_0().opacity(t).child(draw(now, t, cx)));
        }
        _ => stack = stack.child(draw(now, 1., cx)),
    }
    stack
}

/// A decoded cover as an image element (what [`crossfade`] layers are drawn with).
pub fn art(image: Art) -> gpui::Img {
    img(ImageSource::Render(image)).object_fit(gpui::ObjectFit::Cover)
}

/// Start loading a cover nothing shows yet (the next song's), so it is there when it is wanted.
pub fn prefetch(src: &Option<ImageSource>, window: &mut Window, cx: &mut App) {
    let _ = resolve(src, window, cx);
}

/// The heart's scale `p` (linear 0..1) of the way through its pop: up to 140% by 40%, back by the
/// end, each leg on CSS's `ease-out` (`heart-pop`, layout.css).
pub fn pop(p: f32) -> f32 {
    let ease = curve(0., 0., 0.58, 1.);
    if p < 0.4 {
        1. + 0.4 * ease.sample(p / 0.4)
    } else {
        1.4 - 0.4 * ease.sample(((p - 0.4) / 0.6).min(1.))
    }
}

/// The loader (`TopifyLoader.svelte`), `side` px square in `color`: the logo's mark in one colour,
/// full on one side fading to a quarter on the other, the light side going round clockwise once
/// every 1.2 s. The turn starts at `since`; whoever draws it keeps frames coming. Under reduced
/// motion the light stays at the top.
pub fn loader(since: Instant, side: f32, color: gpui::Hsla, still: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let turn = if still { 0. } else { (since.elapsed().as_secs_f32() / 1.2).fract() };
            let k = side / 270.;
            let mut path = PathBuilder::fill();
            // The mark is one half and the same half turned upside down.
            for flip in [false, true] {
                let at = |x: f32, y: f32| {
                    let (x, y) = if flip { (270. - x, 270. - y) } else { (x, y) };
                    point(b.origin.x + px(x * k), b.origin.y + px(y * k))
                };
                let round = |r: f32| point(px(r * k), px(r * k));
                path.move_to(at(100., 0.));
                path.line_to(at(185., 0.));
                path.arc_to(round(85.), px(0.), false, true, at(270., 85.));
                path.line_to(at(270., 170.));
                path.line_to(at(185., 170.));
                path.line_to(at(185., 115.));
                path.arc_to(round(30.), px(0.), false, false, at(155., 85.));
                path.line_to(at(100., 85.));
                path.close();
            }
            if let Ok(path) = path.build() {
                let light = gpui::linear_gradient(
                    (180. + 360. * turn) % 360.,
                    gpui::linear_color_stop(color, 0.),
                    gpui::linear_color_stop(color.opacity(0.25), 1.),
                );
                window.paint_path(path, light);
            }
        },
    )
    .size(px(side))
    .flex_none()
}

/// [`loader`] where nothing says when the wait began: it keeps its own frames coming.
pub fn waiting(side: f32, color: gpui::Hsla, cx: &App) -> impl IntoElement {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let still = still(cx);
    gpui::div()
        .flex_none()
        .on_prepaint(move |_, window, _| {
            if !still {
                window.request_animation_frame()
            }
        })
        .child(loader(*START, side, color, still))
}

/// Eased mouse-wheel scrolling, for the whole window: a notch of a wheel (`ScrollDelta::Lines`)
/// is taken before anything scrolls and handed back as small pixel steps over about 180 ms, the
/// way WebKit scrolls the Tauri app. Touchpads already send pixels and pass straight through, so
/// does a sideways wheel. Every scroller in the window gets it unchanged, its own handlers
/// included (a list's "load more near the end" still sees each step).
pub fn smooth_wheel() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|ev: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || still(cx) {
                    return;
                }
                let ScrollDelta::Lines(lines) = ev.delta else { return };
                if lines.y == 0. || lines.x.abs() > lines.y.abs() {
                    return;
                }
                cx.stop_propagation();
                let dy = ev.delta.pixel_delta(window.line_height()).y;
                push(dy, ev.position, ev.modifiers, window, cx);
            });
        },
    )
    .absolute()
    .size_0()
}

/// Page Up, Page Down, Home and End (`keys`): `dy` pixels, a wheel's sign (up is positive), for
/// whatever scrolls at `at`, eased as the wheel is, or in one step under reduced motion. Keyboard
/// input hides hovers, so the pointer GPUI moves to `at` lights nothing there.
pub fn scroll_at(at: gpui::Point<Pixels>, dy: Pixels, window: &Window, cx: &mut App) {
    push(dy, at, gpui::Modifiers::default(), window, cx);
}

/// Adds `dy` to what the glide still has to scroll, stepped out at `at`.
fn push(
    dy: Pixels,
    at: gpui::Point<Pixels>,
    modifiers: gpui::Modifiers,
    window: &Window,
    cx: &mut App,
) {
    let snap = still(cx);
    let start = GLIDE.with_borrow_mut(|g| {
        // A turn of the wheel the other way drops what was still to come.
        if g.left.signum() != dy.signum() {
            g.left = px(0.);
        }
        g.left += dy;
        g.at = at;
        g.modifiers = modifiers;
        g.snap = snap;
        !std::mem::replace(&mut g.running, true)
    });
    if start {
        glide(window.window_handle(), cx);
    }
}

#[derive(Default)]
struct Glide {
    left: Pixels,
    at: gpui::Point<Pixels>,
    modifiers: gpui::Modifiers,
    /// All of it in the next step (reduced motion).
    snap: bool,
    running: bool,
}

thread_local! {
    static GLIDE: RefCell<Glide> = RefCell::new(Glide::default());
}

/// How quickly the glide closes on its target: 1 - 1/e of the way every 45 ms.
const GLIDE_TAU: f32 = 0.045;

/// Steps what the wheel asked for out as pixel scrolls, on a 120 Hz clock of its own: it does not
/// wait on frames, which stop coming once a list hits its end.
fn glide(win: AnyWindowHandle, cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut last = Instant::now();
        loop {
            cx.background_executor().timer(Duration::from_millis(8)).await;
            let dt = last.elapsed().as_secs_f32();
            last = Instant::now();
            let step = GLIDE.with_borrow_mut(|g| {
                let mut take = g.left * (1. - (-dt / GLIDE_TAU).exp());
                if g.snap || (g.left - take).abs() < px(0.5) {
                    take = g.left;
                }
                g.left -= take;
                g.running = g.left != px(0.);
                (take, g.at, g.modifiers, g.running)
            });
            let (take, at, modifiers, more) = step;
            let ev = ScrollEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.), take)),
                modifiers,
                touch_phase: TouchPhase::Moved,
                source: gpui::ScrollSource::Pointer,
            };
            let gone = win
                .update(cx, |_, window, cx| {
                    window.dispatch_event(gpui::PlatformInput::Scroll(ev), cx);
                })
                .is_err();
            if gone || !more {
                if gone {
                    GLIDE.with_borrow_mut(|g| *g = Glide::default());
                }
                break;
            }
        }
    })
    .detach();
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_goes_the_short_way_round_and_greys_take_the_hue() {
        let c = |h, s| gpui::Hsla { h, s, l: 0.5, a: 1. };
        let h = mix(c(0.95, 1.), c(0.05, 1.), 0.5).h;
        assert!(h < 1e-3 || h > 1. - 1e-3, "{h}");
        assert_eq!(mix(c(0.3, 0.), c(0.7, 1.), 0.2).h, 0.7);
        assert_eq!(mix(c(0.3, 1.), c(0.7, 1.), 1.).l, 0.5);
        assert_eq!(lerp(8., 0., 0.25), 6.);
    }

    #[test]
    fn the_pop_peaks_at_two_fifths() {
        assert_eq!(pop(0.), 1.);
        assert!((pop(0.4) - 1.4).abs() < 1e-3);
        assert!((pop(1.) - 1.).abs() < 1e-3);
    }
}
