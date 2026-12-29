//! Settings, a page of its own: one list of every section under its heading, with the search at the
//! top. Drawn by hand (`rows.rs`) on kit controls (switches, inputs, sliders, segmented pickers).

mod about;
pub(super) mod appearance;

mod data;
mod discord;
mod general;
mod hotkeys;
mod playback;
pub(super) mod rows;
mod scrobble_import;
mod scrobbling;
mod search;
mod sources;
pub(super) mod translate;
mod vocals;

/// The karaoke section's first row: where karaoke's own "Karaoke settings" lands.
pub(super) const KARAOKE: &str = "karaoke.settings.model";

/// The Experimental pill, for a screen outside Settings (karaoke's panel and setup).
pub(super) fn badge(text: String, cx: &App) -> gpui::Div {
    rows::badge(text, cx)
}
pub(super) use scrobble_import::dropped as scrobble_dropped;
pub(super) use scrobbling::{listenbrainz_problem, on_event as scrobbling_event};

use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Div, Entity, FocusHandle, FontWeight,
    KeyDownEvent, ScrollHandle, SharedString, Subscription, WeakEntity, Window,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::slider::SliderState;
use gpui_component::ActiveTheme as _;
use topify_core::state::AppState;

use super::{motion, widgets};
use crate::i18n::t;
use crate::theme;
use rows::{Lit, Places, Section};

/// Makes every view again, for a change in language (stored strings, and YouTube answers in it).
pub(super) type Redraw = Rc<dyn Fn(&mut App)>;

/// The page's parts, in order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Tab {
    General,
    Themes,
    Playback,
    Discord,
    Scrobbling,
    Hotkeys,
    Devices,
    Data,
    About,
}

impl Tab {
    const ALL: [Tab; 9] = [
        Tab::General,
        Tab::Themes,
        Tab::Playback,
        Tab::Hotkeys,
        Tab::Discord,
        Tab::Scrobbling,
        Tab::Devices,
        Tab::Data,
        Tab::About,
    ];

    /// The web's tab id: `settings.tabs.<id>` and `<id>_hint`.
    fn id(self) -> &'static str {
        match self {
            Tab::General => "general",
            Tab::Themes => "themes",
            Tab::Playback => "playback",
            Tab::Discord => "discord",
            Tab::Scrobbling => "scrobbling",
            Tab::Hotkeys => "hotkeys",
            Tab::Devices => "devices",
            Tab::Data => "data",
            Tab::About => "about",
        }
    }

    fn label(self) -> String {
        t(&format!("settings.tabs.{}", self.id()))
    }
}

/// The widest the list gets, and the page width from which a part's preview stands beside its rows.
const MAX_W: f32 = 1040.;
const ASIDE: f32 = 860.;

/// A part's name, by the key search finds it by.
fn heading_key(tab: Tab) -> SharedString {
    format!("settings.tabs.{}", tab.id()).into()
}

pub(super) struct Settings {
    state: Arc<AppState>,
    redraw: Redraw,
    /// The part shown.
    tab: Tab,
    query: Entity<InputState>,
    pub(super) focus: FocusHandle,
    scroll: ScrollHandle,
    /// Where each row was drawn last, by its title key, in the pane's content: search scrolls to
    /// one and lights it.
    places: Places,
    /// A search hit to scroll to once its tab has drawn.
    land: Option<SharedString>,
    /// The search hit being lit, and since when.
    lit: Option<(SharedString, Instant)>,
    /// The crossfade length (Playback). Created here: the tab is built again on every draw.
    fade: Entity<SliderState>,
    /// General: the language list open under its row, and its filter.
    lang_open: bool,
    lang_query: Entity<InputState>,
    /// Playback: every blocked artist listed, not only the first five.
    all_blocked: bool,
    /// Playback: how lyrics look, the panel the lyrics footer opens. Made as the tab first draws,
    /// so its sample line plays then.
    lyrics_look: Option<Entity<super::lyrics::Look>>,
    /// Playback: the lyrics sources list, a row held and the rows' glide.
    sources: sources::Sources,
    /// Data and storage: the proxy field, the measured sizes, a clear in progress.
    proxy: Entity<InputState>,
    usage: Option<data::Usage>,
    clearing: bool,
    /// Data and storage: the automatic backups' interval field and unit, the interval they were
    /// filled from, a save on its way, and what the last save or check said.
    backup: data::BackupForm,
    /// A two-click action armed (karaoke's Delete and Clear cache), and the arming that set it:
    /// it falls back after a few seconds, unless armed again meanwhile.
    confirm: Option<&'static str>,
    confirm_gen: u64,
    /// Appearance: the tint, roundness and font sliders and inputs.
    look: appearance::Look,
    /// Discord: the card's layout as core keeps it, its app name field, the edit count that lets
    /// only the last edit save, and the dropdown open.
    rpc: serde_json::Value,
    rpc_name: Entity<InputState>,
    rpc_gen: u64,
    open_select: Option<&'static str>,
    /// Scrobbling: the config being edited, its fields, the profiles, the track editor.
    scrob: scrobbling::Scrobbling,
    /// Playback: the fields of the listener's own AI, for translated lyrics.
    translator: translate::Form,
    /// Devices: the link's page, kept while the page is.
    devices: Option<Entity<super::devices::DevicesPage>>,
    _subs: Vec<Subscription>,
}

impl Settings {
    pub(super) fn new(
        state: Arc<AppState>,
        redraw: Redraw,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("settings.search.placeholder")));
        let lang_query = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t("settings.general.language_search"))
        });
        let proxy = cx.new(|cx| {
            let mut s =
                InputState::new(window, cx).placeholder(t("settings.general.proxy_placeholder"));
            s.set_value(state.db.get_setting("proxy").unwrap_or_default(), window, cx);
            s
        });
        let rpc = discord::load(&state);
        let rpc_name = cx.new(|cx| {
            let mut s =
                InputState::new(window, cx).placeholder(t("settings.discord.app_name_placeholder"));
            s.set_value(rpc["app_name"].as_str().unwrap_or("").to_owned(), window, cx);
            s
        });
        let fade = playback::crossfade_slider(&state, cx);
        let look = appearance::Look::new(&state, window, cx);
        let karaoke = super::karaoke::model(cx);
        karaoke.update(cx, |k, cx| k.refresh(cx));
        let backup = data::BackupForm::new(window, cx);
        let mut subs = vec![
            cx.observe(&fade, |_, _, cx| cx.notify()),
            cx.observe_global_in::<super::backup::Backups>(
                window,
                |this: &mut Self, window, cx| {
                    this.backup.follow(window, cx);
                    cx.notify()
                },
            ),
            cx.observe(&karaoke, |_, _, cx| cx.notify()),
            cx.observe_global::<super::updates::Updates>(|_, cx| cx.notify()),
            // A device linked or unlinked, Match switched, and a look that came with it.
            cx.observe(&super::devices::model(cx), |_, _, cx| cx.notify()),
            cx.observe_global_in::<super::linked::Arrived>(window, |this, window, cx| {
                this.follow_look(window, cx)
            }),
            // A hotkey's status, a press lighting its row, a recording.
            cx.observe(&super::hotkeys::entity(cx), |_, _, cx| cx.notify()),
            // A recording left running when the page goes keeps the keys let go: give them back.
            cx.on_release(|_, cx| {
                super::hotkeys::entity(cx).update(cx, |h, cx| h.stop_recording(cx));
            }),
        ];
        subs.extend(look.subscriptions(window, cx));
        let (scrob, scrob_subs) = scrobbling::Scrobbling::new(&state, window, cx);
        subs.extend(scrob_subs);
        let (translator, translator_subs) = translate::Form::new(&state.db, window, cx);
        subs.extend(translator_subs);
        let mut this = Settings {
            state,
            redraw,
            tab: Tab::General,
            query,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            places: Rc::default(),
            land: None,
            confirm: None,
            confirm_gen: 0,
            lit: None,
            fade,
            lang_open: false,
            lang_query,
            all_blocked: false,
            lyrics_look: None,
            sources: Default::default(),
            proxy,
            usage: None,
            clearing: false,
            backup,
            look,
            rpc,
            rpc_name,
            rpc_gen: 0,
            open_select: None,
            scrob,
            translator,
            devices: None,
            _subs: subs,
        };
        this.measure(cx);
        this.scrob_opened(window, cx);
        this.subscribe_inputs(cx);
        // Its own: the field outlives a change of language, which subscribes the others again.
        let amount = this.backup.amount.clone();
        this._subs.push(cx.subscribe_in(
            &amount,
            window,
            |this: &mut Self, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_interval(window, cx);
                }
            },
        ));
        this
    }

    /// Draw again as the search or the language filter is typed in.
    fn subscribe_inputs(&mut self, cx: &mut Context<Self>) {
        self._subs.push(cx.subscribe(&self.query, |this: &mut Self, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.lit = None;
                cx.notify();
            }
        }));
        self._subs.push(cx.subscribe(&self.lang_query, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        self._subs.push(cx.subscribe(
            &self.rpc_name,
            |this: &mut Self, input, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    let name = input.read(cx).value().to_string();
                    this.set_rpc("app_name", serde_json::Value::String(name), cx);
                }
            },
        ));
    }

    /// The setting at `key`, `default` when it was never written.
    fn on(&self, key: &str, default: bool) -> bool {
        match self.state.db.get_setting(key).as_deref() {
            Some(v) => v == "true",
            None => default,
        }
    }

    /// A switch kept under `key` as "true" or "false"; `apply` runs after the write.
    fn flag(
        &self,
        key: &'static str,
        default: bool,
        cx: &Context<Self>,
        apply: impl Fn(&Arc<AppState>, bool, &mut App) + 'static,
    ) -> gpui_component::switch::Switch {
        let (st, view) = (self.state.clone(), cx.entity().downgrade());
        rows::switch(key, self.on(key, default), move |on, _, cx| {
            st.db.set_setting(key, if on { "true" } else { "false" });
            apply(&st, on, cx);
            redraw(&view, cx);
        })
    }

    /// Shows `tab`'s part, or the row whose title key is `land`, the search cleared.
    pub(super) fn show(
        &mut self,
        tab: Tab,
        land: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The results drew last: the list measures its rows again.
        self.places.borrow_mut().clear();
        self.clear_query(window, cx);
        self.tab = tab;
        // A part's own name is not a row: the part opens at its top.
        self.land = land.filter(|key| *key != heading_key(tab));
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }

    fn clear_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.query.read(cx).value().is_empty() {
            self.query.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Whether a field has the keyboard: "/" is a character there, not the search key.
    fn typing(&self, window: &Window, cx: &App) -> bool {
        [&self.query, &self.lang_query, &self.proxy, &self.rpc_name]
            .iter()
            .any(|s| gpui::Focusable::focus_handle(s.read(cx), cx).is_focused(window))
            || self.look.typing(window, cx)
            || self.scrob.typing(window, cx)
            || self.translator.typing(window, cx)
    }

    fn searching(&self, cx: &App) -> bool {
        !self.query.read(cx).value().trim().is_empty()
    }

    /// The first Esc shuts an open picker or list, then clears the search, then shuts the language
    /// list; only then the page.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.look.close_popups() || self.open_select.take().is_some() {
        } else if self.searching(cx) {
            self.clear_query(window, cx);
        } else if self.lang_open {
            self.lang_open = false;
            self.lang_query.update(cx, |s, cx| s.set_value("", window, cx));
        } else {
            return false;
        }
        cx.notify();
        true
    }

    /// The title, and the search at its end.
    fn header(&self, searching: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let search = Input::new(&self.query)
            .prefix(widgets::icon("Search01Icon").size(px(15.)).text_color(muted))
            .cleanable(searching)
            .rounded(theme::radius_4xl())
            .text_sm();
        div()
            .flex_none()
            .w_full()
            .px_6()
            .pt_6()
            .pb_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(theme::heading())
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .child(t("settings.title")),
            )
            .child(div().w(px(240.)).flex_none().child(search))
            .into_any_element()
    }

    fn content(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) -> Vec<Section> {
        match tab {
            Tab::General => self.general(window, cx),
            Tab::Themes => self.appearance(window, cx),
            Tab::Playback => self.playback(window, cx),
            Tab::Discord => self.discord(window, cx),
            Tab::Scrobbling => self.scrobbling(window, cx),
            Tab::Hotkeys => self.hotkeys(window, cx),
            Tab::Devices => {
                let d = self.devices.get_or_insert_with(|| {
                    let st = self.state.clone();
                    cx.new(|cx| super::devices::DevicesPage::new(st, window, cx))
                });
                vec![Section::bare(gpui::AnyView::from(d.clone()))]
            }
            Tab::Data => self.data(window, cx),
            Tab::About => self.about(window, cx),
        }
    }

    /// The parts as chips, the one shown lit; none while the search answers from all of them.
    fn parts(&self, searching: bool, cx: &mut Context<Self>) -> Div {
        div().flex_none().w_full().px_6().pb_4().flex().flex_wrap().gap_2().children(Tab::ALL.map(
            |tab| {
                widgets::chip(tab.id(), tab.label(), !searching && tab == self.tab, cx).on_click(
                    cx.listener(move |this, _, window, cx| this.show(tab, None, window, cx)),
                )
            },
        ))
    }

    /// The part shown. Discord's and scrobbling's cards stand beside their rows, or under them
    /// where the page is too narrow for both.
    fn list(&mut self, lit: Lit, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let tab = self.tab;
        let sections = self.content(tab, window, cx);
        let rows = rows::sections(sections, lit, &self.places, &self.scroll, cx);
        let aside = match tab {
            Tab::Discord => Some(self.discord_preview(cx)),
            Tab::Scrobbling => Some(self.scrobble_preview(cx)),
            _ => None,
        };
        let beside = aside.is_some() && width >= ASIDE;
        div()
            .flex()
            .gap_8()
            .when(width < ASIDE, |d| d.flex_col())
            .child(rows.min_w_0().map(|d| if beside { d.flex_1() } else { d.w_full() }))
            .children(aside)
    }

    /// The lit search hit, with how far its fade has run; asks for frames while it runs.
    fn lit(&mut self, window: &mut Window) -> Option<(SharedString, u64, f32)> {
        let (key, since) = self.lit.clone()?;
        let t = since.elapsed().as_secs_f32() / rows::FLASH.as_secs_f32();
        if t >= 1. {
            self.lit = None;
            return None;
        }
        window.request_animation_frame();
        Some((key, motion::hash(since), t))
    }

    /// Scroll to a search hit once its row has a place, centred as `scrollIntoView` puts it.
    fn land(&mut self, window: &mut Window) {
        let Some(key) = self.land.clone() else { return };
        let Some(at) = self.places.borrow().get(&key).copied() else {
            // The list has not drawn yet; once it has, a row it did not draw is not coming.
            if self.places.borrow().is_empty() {
                window.request_animation_frame();
            } else {
                self.land = None;
            }
            return;
        };
        self.land = None;
        let view = self.scroll.bounds();
        let want = at.origin.y - (view.size.height - at.size.height) / 2.;
        let max = self.scroll.max_offset().y;
        self.scroll.set_offset(gpui::point(px(0.), -want.clamp(px(0.), max)));
        self.lit = Some((key, Instant::now()));
        window.request_animation_frame();
    }
}

/// A window without room for a tab's preview beside its rows.
fn narrow(window: &Window) -> bool {
    crate::ui::page_size(window).width < px(1024.)
}

fn redraw(view: &WeakEntity<Settings>, cx: &mut App) {
    let _ = view.update(cx, |_, cx| cx.notify());
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let searching = self.searching(cx);
        let width = (super::frame::page_width(window, cx) - 48.).min(MAX_W);
        let header = self.header(searching, cx);
        let parts = self.parts(searching, cx);
        self.land(window);
        let lit = self.lit(window);
        let body = if searching {
            self.results(cx)
        } else {
            let lit: Lit = lit.as_ref().map(|(k, n, t)| (k.as_ref(), *n, *t));
            self.list(lit, width, window, cx).into_any_element()
        };
        // The bar hangs on the still wrapper: inside the scrolled box it sizes itself to its own
        // layout bounds, which move with the offset, so it rode up with the rows.
        let scroller = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id("settings-scroll")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(div().w(px(width + 48.)).px_6().pt_2().pb_12().child(body)),
            )
            .vertical_scrollbar(&self.scroll);
        div()
            .id("settings")
            .key_context("Settings")
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .capture_action(cx.listener(|this, _: &gpui_base::actions::Cancel, window, cx| {
                if this.escape(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &gpui_component::input::Escape, window, cx| {
                if this.escape(window, cx) {
                    cx.stop_propagation();
                }
            }))
            // Enter opens the first hit, or ends a typed value. Let through, it is the dialog's own
            // Confirm, which closes Settings.
            .on_action(cx.listener(|this, _: &gpui_base::actions::Confirm, window, cx| {
                if this.searching(cx) {
                    if let Some(hit) = this.hits(cx).into_iter().next() {
                        this.open_hit(hit, window, cx);
                    }
                }
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let k = &ev.keystroke;
                if k.key == "/"
                    && !k.modifiers.control
                    && !k.modifiers.platform
                    && !k.modifiers.alt
                    && !this.typing(window, cx)
                {
                    this.query.update(cx, |s, cx| s.focus(window, cx));
                    cx.stop_propagation();
                }
            }))
            // A file dropped here is a scrobbler's export, not the window's own drop.
            .when(self.tab == Tab::Scrobbling, |d| {
                d.on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    cx.stop_propagation();
                    if let Some(path) = paths.paths().first() {
                        this.read_import(path.clone(), window, cx);
                    }
                }))
            })
            .child(header)
            .child(parts)
            .child(scroller)
    }
}
