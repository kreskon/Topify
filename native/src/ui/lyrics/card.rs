//! The lyrics' card beside the page (`side.rs`): the lyrics in small. The line being sung grows and
//! is swept word by word, under the one before it and over the next ones, and the lines glide up one
//! after another as the song goes on, a little before the singer gets there.

use super::*;

/// The card's lines: five of them, fewer when some wrap.
pub(in crate::ui) const HEIGHT: f32 = 160.;
const SIZE: f32 = 17.;
const LEADING: f32 = 1.3;
const GAP: f32 = 6.;
/// How long before a line is sung the card moves to it, in ms.
const LEAD: f64 = 500.;

/// How much of a line shows, `y` from the top of a card `view` high: it fades as it leaves over the
/// top, and one that does not fit at the bottom waits unseen rather than cut in half.
fn seen(y: f32, h: f32, view: f32) -> f32 {
    let above = 1. + y / h.max(1.);
    let below = 1. + (view - y - h) / 16.;
    above.min(below).clamp(0., 1.)
}

pub(in crate::ui) struct CardLyrics {
    playback: Entity<Playback>,
    lyrics: Entity<NowLyrics>,
    scroll: ScrollHandle,
    /// The lyric last laid out: until it is this one, the lines' bounds are another's.
    laid_out: Option<Arc<Lyrics>>,
    guessed: Option<(Arc<Lyrics>, Rc<Vec<Vec<LyricWord>>>)>,
    runs: HashMap<(usize, u8), Entity<Run>>,
    drawn: (isize, isize, bool),
    ease: Easing,
    /// The line the card was last moved to, and whether it got there line by line.
    moved: (isize, bool),
    wake: Option<Task<()>>,
}

/// The playing song's lyrics have lines to put in the card.
pub(in crate::ui) fn has_card(l: &NowLyrics, pb: &Playback) -> bool {
    let now = pb.now.as_ref().map(|s| &s.video_id);
    let ly = l.lyrics.as_deref().filter(|ly| now == Some(&l.id) && !ly.instrumental);
    ly.is_some_and(|ly| ly.lines.iter().any(|l| !l.text.trim().is_empty()))
}

/// The line being sung, and the one the card shows it by: half a second ahead, as in the lyrics.
fn places_in(l: &NowLyrics, pb: &Playback) -> (isize, isize) {
    synced(l, pb).map_or((-1, -1), |ly| {
        let ms = pb.song_secs() * 1000. - ly.offset_ms as f64;
        (line_at(&ly.lines, ms), line_at(&ly.lines, ms + LEAD))
    })
}

impl CardLyrics {
    pub(in crate::ui) fn new(models: &Models, cx: &mut Context<Self>) -> Self {
        let follow = |this: &mut Self, cx: &mut Context<Self>| {
            let pb = this.playback.read(cx);
            let (at, to) = places_in(this.lyrics.read(cx), pb);
            if (at, to, pb.playing) != this.drawn {
                cx.notify();
            }
        };
        cx.observe(&models.playback, move |this, _, cx| follow(this, cx)).detach();
        crate::model::on_tick(&models.playback, cx, follow).detach();
        cx.observe(&models.lyrics, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Prefs>(|_, cx| cx.notify()).detach();
        CardLyrics {
            playback: models.playback.clone(),
            lyrics: models.lyrics.clone(),
            scroll: ScrollHandle::new(),
            laid_out: None,
            guessed: None,
            runs: HashMap::new(),
            drawn: (-2, -2, false),
            ease: Easing::cubic_bezier(0.86, 0., 0.2, 1.).expect("a valid curve"),
            moved: (-1, true),
            wake: None,
        }
    }

    /// Draws again when the next line starts or comes up: the ticks come only four times a second.
    fn wake_at_next(&mut self, ly: &Lyrics, ms: f64, speed: f64, cx: &mut Context<Self>) {
        let times = ly.lines.iter().filter_map(|l| l.time_ms.map(|t| t as f64));
        let next = times.flat_map(|t| [t, t - LEAD]).filter(|&t| t > ms).reduce(f64::min);
        self.wake = next.map(|t| {
            let wait = Duration::from_secs_f64(((t - ms) / speed.max(0.01) + 1.) / 1000.);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
        });
    }
}

impl Render for CardLyrics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .id("card-lyrics")
            .size_full()
            .overflow_hidden()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .font_family(theme::heading())
            .font_weight(FontWeight::BOLD)
            .text_size(px(SIZE))
            .line_height(relative(LEADING));
        let pb = self.playback.read(cx);
        let (playing, speed, secs) = (pb.playing, pb.speed, pb.song_secs());
        let l = self.lyrics.read(cx);
        let (active, to) = places_in(l, pb);
        let ly = l.lyrics.clone().filter(|_| has_card(l, pb));
        self.drawn = (active, to, playing);
        let Some(ly) = ly else {
            (self.laid_out, self.wake) = (None, None);
            self.runs.clear();
            return body;
        };
        let ink = ink(window, cx);
        let (fg, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
        if !ly.synced {
            // Nothing says where the song is: the first lines, as many as fit.
            let lines = ly.lines.iter().map(|l| l.text.trim()).filter(|t| !t.is_empty()).take(7);
            return body.gap(px(GAP)).text_color(fg).children(lines.map(|t| {
                div()
                    .flex_none()
                    .when(gpui::reads_right_to_left(t), |d| d.text_right())
                    .child(t.to_owned())
            }));
        }
        let ms = secs * 1000. - ly.offset_ms as f64;
        let prefs = cx.try_global::<Prefs>().copied().unwrap_or_default();
        let whole = prefs.fill == Fill::Line;
        let guessed = match &self.guessed {
            _ if whole || !prefs.guess => Rc::default(),
            Some((of, g)) if Arc::ptr_eq(of, &ly) => g.clone(),
            _ => {
                let g = Rc::new(guess(&ly.lines));
                self.guessed = Some((ly.clone(), g.clone()));
                g
            }
        };
        let (fade_word, fade_guess) =
            (fade_for(prefs.fill, false, cx), fade_for(prefs.fill, true, cx));

        // Each line's place in the card at rest, from the last frame: what glides is inside them.
        let laid = self.laid_out.as_ref().is_some_and(|of| Arc::ptr_eq(of, &ly));
        let view = self.scroll.bounds();
        let places: Option<Vec<(f32, f32)>> = (0..ly.lines.len())
            .map(|j| {
                let b = self.scroll.bounds_for_item(j).filter(|_| laid)?;
                Some((f32::from(b.top() - view.top()), f32::from(b.size.height)))
            })
            .collect();
        if places.is_none() {
            self.laid_out = Some(ly.clone());
            window.request_animation_frame();
        }
        // The line before stays in sight over it.
        let rest = (to - 1).max(0) as usize;
        let up = places.as_ref().and_then(|p| p.get(rest)).map_or(0., |p| p.0);
        if to != self.moved.0 {
            // Line by line to the next one; a seek moves them all as one, or they would cross.
            self.moved = (to, to == self.moved.0 + 1);
        }

        let mut used = Vec::new();
        let mut lines = Vec::with_capacity(ly.lines.len());
        for (ix, line) in ly.lines.iter().enumerate() {
            let i = ix as isize;
            let on = motion::follow(
                ("card-on", ix),
                i == active,
                LINE_HOVER,
                motion::line_curve(),
                false,
                window,
                cx,
            );
            let color = sweep::oklab_mix(muted, ink.lit, on);
            // Each line glides on its own time, the ones ahead of the motion first.
            let up = if places.is_some() {
                let rel = if self.moved.1 { i - to } else { 0 };
                let dur = Duration::from_secs_f32(scroll_ms(rel, rel < 0) / 1000.);
                let glide = Transition::new(dur).easing(self.ease.clone());
                // Another lyric starts at its own line, not gliding there from the last one's.
                let id = ElementId::from(("card-up", Arc::as_ptr(&ly) as usize ^ (ix << 48)));
                gpui_base::transition(id, up, glide, window, cx)
            } else {
                up
            };
            // The rest are a step smaller, in a box that narrows with them, so they wrap the same.
            let k = if ink.still { 1. } else { motion::lerp(0.96, 1., on) };
            let font = sweep::quantize(SIZE * k);
            let text = line.text.trim();
            let own = line.words.as_deref().filter(|w| !w.is_empty());
            let all = own.or(guessed.get(ix).map(Vec::as_slice)).unwrap_or_default();
            // The backing vocals stay in the lyrics, unless they are all the line has.
            let lead: Vec<&LyricWord> = all.iter().filter(|w| !w.bg).collect();
            let words = if lead.is_empty() { all.iter().collect() } else { lead };
            let content = if !words.is_empty() {
                // The line before keeps its run while a held note's glow lets go.
                let glow = (i == active || i == active - 1) && !whole;
                let part = Part {
                    key: (ix, 0),
                    offset_ms: ly.offset_ms,
                    sung: i == active && !whole,
                    glow,
                    weight: FontWeight::BOLD,
                    fade: if own.is_none() { fade_guess } else { fade_word },
                };
                swept(&mut self.runs, &self.playback, &words, ms, part, &ink, &mut used, cx)
            } else if text.is_empty() || text == "♪" {
                let since = (i == active).then(|| ms - line.time_ms.unwrap_or(0) as f64);
                if since.is_some() && playing && !ink.still {
                    window.request_animation_frame();
                }
                div()
                    .h(px(SIZE * LEADING))
                    .flex()
                    .items_center()
                    .child(sweep::note(SIZE * 1.1, color, 1., since, &ink))
                    .into_any_element()
            } else {
                div().child(text.to_owned()).into_any_element()
            };
            let past = if i < active { 0.55 } else { 0.7 };
            // Unseen until the lines have a place, or a new song would flash its first ones.
            let shown = places.as_ref().map_or(0., |p| seen(p[ix].0 - up, p[ix].1, HEIGHT));
            lines.push(
                div().flex_none().w_full().pb(px(GAP)).child(
                    div()
                        .relative()
                        .top(px(-up))
                        .w(relative(font / SIZE))
                        .when(gpui::reads_right_to_left(text), |d| d.ml_auto().text_right())
                        .text_size(px(font))
                        .line_height(px(SIZE * LEADING))
                        .text_color(color)
                        .opacity(shown * motion::lerp(past, 1., on))
                        .child(content),
                ),
            );
        }
        self.runs.retain(|k, _| used.contains(k));
        if playing {
            self.wake_at_next(&ly, ms, speed, cx);
        } else {
            self.wake = None;
        }
        body.children(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::seen;

    #[test]
    fn a_line_fades_out_over_the_top_and_waits_below_until_it_fits() {
        assert_eq!(seen(0., 28., 160.), 1.);
        assert_eq!(seen(-14., 28., 160.), 0.5);
        assert_eq!(seen(-28., 28., 160.), 0.);
        assert_eq!(seen(132., 28., 160.), 1.);
        assert_eq!(seen(140., 28., 160.), 0.5);
        assert_eq!(seen(150., 28., 160.), 0.);
    }
}
