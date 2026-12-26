//! The window's titlebar (`Titlebar.svelte`), past the web's (D77). The browser's group at the
//! left; in the middle a search field with the typeahead under it, which also opens a pasted link
//! and offers a copied one; at the right Listen Together and the account, whose menu holds the
//! rest, beside the window's buttons.

use std::sync::Arc;
use std::time::Duration;

use gpui::Focusable as _;
use gpui::{
    div, img, prelude::*, px, AnyView, App, Context, Entity, EventEmitter, Global, Hsla,
    MouseButton, StyleRefinement, Window,
};
use gpui_base::ElementExt as _;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::WindowExt as _;
use gpui_component::{ActiveTheme as _, TitleBar};
use innertube::BrowseItem;
use serde_json::Value;
use topify_core::state::AppState;

use super::nav::Page;
use super::settings::Tab;
use super::suggest::{self, Host, Typeahead};
use super::widgets::icon;
use super::{account, cards, close_main, motion, nav, palette, together, Shell};
use crate::i18n::{t, tf};
use crate::theme;

/// What the status buttons show. App-wide, so Settings and the engine's events can change it; the
/// shell observes it.
pub(super) struct Status {
    /// The `discord_rpc` setting.
    discord_on: bool,
    /// Discord's socket is open: the app runs and shows the card.
    discord_live: bool,
    /// The Last.fm account scrobbled to, when one is connected.
    lastfm: Option<String>,
}

impl Global for Status {}

/// Read the switches once, then follow Discord: the presence thread opens its socket when the
/// Discord app starts and drops it when it quits, and tells nobody, so this looks every few
/// seconds. Only a changed answer redraws.
pub(super) fn init(state: &Arc<AppState>, cx: &mut App) {
    cx.set_global(Status {
        discord_on: state.db.get_setting("discord_rpc").as_deref() == Some("true"),
        discord_live: state.discord_connected(),
        lastfm: lastfm_user(&topify_core::lastfm::status(state)),
    });
    let st = state.clone();
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(Duration::from_secs(3)).await;
        let live = st.discord_connected();
        cx.update(|cx| {
            if cx.global::<Status>().discord_live != live {
                cx.update_global::<Status, _>(|s, _| s.discord_live = live);
            }
        });
    })
    .detach();
}

fn lastfm_user(v: &Value) -> Option<String> {
    (v["connected"].as_bool() == Some(true))
        .then(|| v["username"].as_str().unwrap_or_default().to_owned())
}

/// Last.fm connected or let go, from Settings or this menu (`lastfm-state`).
pub(super) fn on_event(name: &str, v: &Value, cx: &mut App) {
    if name != "lastfm-state" {
        return;
    }
    let user = lastfm_user(v);
    if cx.global::<Status>().lastfm != user {
        cx.update_global::<Status, _>(|s, _| s.lastfm = user);
    }
}

/// The Discord switch flipped, in Settings or here.
pub(in crate::ui) fn discord_switched(on: bool, cx: &mut App) {
    let live = nav::state(cx).discord_connected();
    cx.update_global::<Status, _>(|s, _| {
        s.discord_on = on;
        s.discord_live = live;
    });
}

/// A plain button in the bar: an icon on the bar's height, the accent washing in on hover. The
/// browser's group draws stronger (`strong`); off, it fades to a quarter and takes no click.
fn plain(
    id: &'static str,
    glyph: &'static str,
    size: f32,
    label: String,
    strong: bool,
    on: bool,
    go: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    motion::hovered(id, move |h, window, cx| {
        // Under a dialog the button is still under the pointer: no label over the scrim.
        let covered = window.has_active_dialog(cx);
        let theme = cx.theme();
        let t = if on { h.t } else { 0. };
        let rest = if strong { theme.foreground.opacity(0.8) } else { theme.muted_foreground };
        let el = div()
            .id(id)
            .when(strong, |d| d.w_9())
            .when(!strong, |d| d.w_9())
            .h(px(HOME))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.foreground.opacity(0.1 * t))
            .rounded_full()
            .when(!on, |d| d.opacity(0.25))
            .when(on, |d| d.cursor_pointer())
            .when(!covered, |d| {
                d.tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
                })
            })
            // The kit's bar starts a window move on a press anywhere in it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| {
                if on {
                    go(window, cx)
                }
            })
            .child(icon(glyph).size(px(size)).text_color(motion::mix(rest, theme.foreground, t)));
        h.track(el).into_any_element()
    })
}

/// What the field holds on `page`: its search on the search page, nothing anywhere else.
pub(super) fn shown_query<'a>(page: &Page, query: &'a str) -> &'a str {
    if *page == Page::Search {
        query
    } else {
        ""
    }
}

/// Where the field sits in the free space between the bar's two sides, `(x0, x1)` in the window,
/// as the last frame laid it out: Home's left offset in that space (the field follows it) and the
/// field's width. The two centre on the window when the field can be at a useful width there, else
/// in the space; up to 460 px. `None` when
/// even the space is too narrow: the bar shows a search button there instead.
fn place(room: (f32, f32), window_w: f32) -> Option<(f32, f32)> {
    const PAD: f32 = 12.;
    const MAX: f32 = 460.;
    let (x0, x1) = room;
    let space = x1 - x0;
    let home = HOME + HOME_GAP;
    if space < 260. + home {
        return None;
    }
    let mid = window_w / 2.;
    let centred = 2. * (mid - x0).min(x1 - mid) - 2. * PAD - home;
    Some(if centred >= 320. {
        let w = centred.min(MAX);
        (mid - (w + home) / 2. - x0, w)
    } else {
        let w = (space - 2. * PAD - home).min(MAX);
        ((space - w - home) / 2., w)
    })
}

/// The round Home button before the field, as tall as the field, and the gap between them.
const HOME: f32 = 32.;
const HOME_GAP: f32 = 8.;

/// Home, one click from anywhere; filled on its page.
fn home_button(here: bool) -> impl IntoElement {
    motion::hovered("title-home", move |h, _, cx| {
        let fg = cx.theme().foreground;
        let el = div()
            .id("title-home")
            .size(px(HOME))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(fg.opacity(if here { 0.16 } else { 0.08 } + 0.05 * h.t))
            .cursor_pointer()
            .tooltip(|window, cx| {
                gpui_component::tooltip::Tooltip::new(t("nav.home")).build(window, cx)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| nav::go(Page::Home, cx))
            .child(icon("Home01Icon").size(px(18.)).text_color(fg.opacity(if here {
                1.
            } else {
                motion::lerp(0.7, 1., h.t)
            })));
        h.track(el).into_any_element()
    })
}

/// The panel under the field is never narrower than this: its rows carry a picture and two lines.
const PANEL_MIN: f32 = 400.;

/// A search typed into the field, for the shell to run on the search page.
pub struct Search(pub String);

/// The search field in the middle (`SearchSuggest.svelte`, as Home's): YouTube's suggestions as
/// you type, Enter on the search page. A pasted link turns the panel into one row that opens it, or
/// a row for each thing to do with it, and focusing the empty field offers a link already on the
/// clipboard. Ctrl+K, named at its right, opens the palette.
pub(super) struct TopSearch {
    input: Entity<InputState>,
    /// The free space between the bar's sides, from the shell's last frame (`place`).
    pub(super) room: std::rc::Rc<std::cell::Cell<Option<(f32, f32)>>>,
    typeahead: Typeahead,
}

impl EventEmitter<Search> for TopSearch {}

impl TopSearch {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("dialogs.link.search_or_paste")));
        cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, _, cx| match ev {
            InputEvent::PressEnter { .. } => this.submit(cx),
            InputEvent::Change => {
                let text = input.read(cx).value().trim().to_owned();
                suggest::typed(this, text, cx);
                cx.notify();
            }
            InputEvent::Focus => {
                suggest::focused(this, cx);
                cx.notify();
            }
            // Clicking anywhere else moves the focus away, which is when the panel goes.
            InputEvent::Blur => {
                this.typeahead.close();
                cx.notify();
            }
        })
        .detach();
        TopSearch { input, room: Default::default(), typeahead: Typeahead::default() }
    }

    /// The field's offset and width this frame, or `None` while it folds to a button.
    pub(super) fn place(&self, window: &Window) -> Option<(f32, f32)> {
        place(self.room.get()?, f32::from(window.viewport_size().width))
    }

    /// Show the search the page landed on, unless the listener is typing the next one.
    pub(super) fn follow(&self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).value() != query && !self.focused(window, cx) {
            self.input.update(cx, |i, cx| i.set_value(query.to_owned(), window, cx));
            cx.notify();
        }
    }

    /// The cursor in the field, over what it holds. False where the bar has no room for a field.
    pub(super) fn take(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.place(window).is_none() {
            return false;
        }
        self.input.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        true
    }

    /// Empty the field and shut what hangs off it. `set_value` sends no change of its own.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| {
            i.set_value("", window, cx);
            i.focus(window, cx);
        });
        self.typeahead.close();
        if cx.global::<nav::Ui>().nav.read(cx).page == Page::Search {
            cx.emit(Search(String::new()));
        }
        cx.notify();
    }

    pub(super) fn focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    pub(super) fn is_empty(&self, cx: &App) -> bool {
        self.input.read(cx).value().is_empty()
    }
}

impl Host for TopSearch {
    fn typeahead(&mut self) -> &mut Typeahead {
        &mut self.typeahead
    }

    fn field(&self) -> &Entity<InputState> {
        &self.input
    }

    fn take_item(&mut self, item: &BrowseItem, cx: &mut Context<Self>) {
        self.typeahead.close();
        cx.notify();
        cards::open_item(item, cx);
    }

    fn take_query(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.set_value(text, window, cx));
        self.submit(cx);
    }

    /// The search runs on the search page (the shell's subscription).
    fn submit(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value().trim().to_owned();
        if !query.is_empty() {
            self.typeahead.close();
            cx.notify();
            cx.emit(Search(query));
        }
    }
}

impl Render for TopSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((left, width)) = self.place(window) else { return div().into_any_element() };
        let theme = cx.theme();
        let (fg, muted, ring) = (theme.foreground, theme.muted_foreground, theme.ring);
        let (border, solid) = (theme.border, theme.background);
        let focused = self.focused(window, cx);
        let typed = !self.input.read(cx).value().is_empty();
        let panel_w = width.max(PANEL_MIN);
        let panel = focused.then(|| suggest::panel(&self.typeahead, panel_w, false, cx)).flatten();

        // At the right: a clear button once the field holds something.
        let end = if typed {
            let this = cx.entity().downgrade();
            motion::hovered("title-search-clear", move |h, _, _| {
                let el = div()
                    .id("title-search-clear")
                    .size(px(20.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::radius_4xl())
                    .bg(fg.opacity(0.08 * h.t))
                    .cursor_pointer()
                    .tooltip(|window, cx| {
                        gpui_component::tooltip::Tooltip::new(t("dialogs.link.clear"))
                            .build(window, cx)
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| this.clear(window, cx));
                    })
                    .child(
                        icon("Cancel01Icon").size(px(12.)).text_color(motion::mix(muted, fg, h.t)),
                    );
                h.track(el).into_any_element()
            })
            .into_any_element()
        } else {
            div().into_any_element()
        };

        let input = self.input.clone();
        let here = cx.global::<nav::Ui>().nav.read(cx).page.clone();
        let (home, browse) = (here == Page::Home, here == Page::Search);
        let top = cx.entity().downgrade();
        let field = motion::hovered("title-search-box", move |h, _, _| {
            let top = top.clone();
            // The search page with nothing searched: genres, moods, what was searched last.
            let browse = plain(
                "title-browse",
                "DashboardSquare02Icon",
                16.,
                t("nav.search"),
                browse,
                true,
                move |window, cx| {
                    nav::go(Page::Search, cx);
                    nav::clear_search(cx);
                    let _ = top.update(cx, |this, cx| {
                        this.input.update(cx, |i, cx| i.set_value("", window, cx));
                        this.typeahead.close();
                        cx.notify();
                    });
                },
            );
            let lit = if focused { 1. } else { h.t };
            let el = div()
                .id("title-search-box")
                .w(px(width))
                .h(px(HOME))
                .pl(px(12.))
                .pr(px(2.))
                .flex()
                .items_center()
                .gap_2()
                .rounded(theme::radius_4xl())
                .border_1()
                .border_color(if focused {
                    ring
                } else {
                    motion::mix(border, fg.opacity(0.16), h.t)
                })
                .bg(if focused { solid } else { fg.opacity(0.08 + 0.05 * lit) })
                .cursor_text()
                .child(icon("Search01Icon").size(px(16.)).flex_none().text_color(muted))
                .child(
                    div().flex_1().min_w_0().h(px(20.)).flex().items_center().child(
                        Input::new(&input)
                            .appearance(false)
                            .h(px(20.))
                            .px_0()
                            .py_0()
                            .text_size(px(13.))
                            .line_height(px(20.)),
                    ),
                )
                .child(end)
                .child(div().flex_none().w_px().h_4().bg(fg.opacity(0.14)))
                .child(browse);
            h.track(el).into_any_element()
        });

        div()
            .size_full()
            .flex()
            .items_center()
            .pl(px(left))
            .gap(px(HOME_GAP))
            .child(home_button(home))
            .child(
                suggest::keys(div().id("title-search").relative(), cx)
                    // The kit's bar starts a window move on a press anywhere in it; a press on
                    // the frame round the text still puts the caret in it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.input.update(cx, |i, cx| i.focus(window, cx))
                    }))
                    .children(panel)
                    .child(field),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{place, shown_query, Page};

    #[test]
    fn the_field_holds_a_search_only_on_the_search_page() {
        assert_eq!(shown_query(&Page::Search, "daft punk"), "daft punk");
        assert_eq!(shown_query(&Page::Home, "daft punk"), "");
    }

    #[test]
    fn the_field_centres_on_the_window_while_it_can() {
        // A 1200 px window, the free space from 150 to 900: Home and a 460 wide field
        // centred on 600.
        assert_eq!(place((150., 900.), 1200.), Some((200., 460.)));
        // Off-centre sides squeeze a centred field under 320: centred in the space instead.
        let (left, w) = place((150., 560.), 800.).unwrap();
        assert_eq!((left, w), (12., 346.));
        // No room at all: the button.
        assert_eq!(place((150., 360.), 640.), None);
    }
}

/// The services switched on, for the account menu: mark, name, how it is, its light, its settings.
pub(super) fn services(cx: &App) -> Vec<(&'static str, &'static str, String, Hsla, Tab)> {
    let status = cx.global::<Status>();
    let discord = status.discord_on.then(|| {
        let live = status.discord_live;
        let line =
            t(if live { "integrations.discord_live" } else { "integrations.discord_waiting" });
        let light = if live { cx.theme().green } else { cx.theme().warning };
        ("DiscordIcon", "Discord", line, light, Tab::Discord)
    });
    let lastfm = status.lastfm.as_ref().map(|user| {
        let line = tf("integrations.lastfm_scrobbling_as", &[("user", user)]);
        ("LastFmIcon", "Last.fm", line, cx.theme().green, Tab::Scrobbling)
    });
    discord.into_iter().chain(lastfm).collect()
}

impl Shell {
    pub(super) fn titlebar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = self.nav.read(cx);
        let (can_back, can_forward) = (nav.can_back(), nav.can_forward());
        // Where there is no room for the field, a search button that opens the palette.
        let search = self.top_search.clone();
        let on_home = nav.page == Page::Home;
        let folded = search.read(cx).place(window).is_none();
        let room = search.read(cx).room.clone();

        // Under Windows' own caption (Use system title bar) its buttons are the window's. Linux
        // needs nothing: the kit reads what the compositor granted, and keeps them where it
        // refused (GNOME).
        let own_buttons = !(cfg!(windows) && super::system_frame(&nav::state(cx).db));
        let bar = TitleBar::new()
            .h(px(super::frame::TOP_H))
            .bg(gpui::transparent_black())
            .border_b_0()
            .when(!cfg!(target_os = "macos"), |bar| bar.pl_0())
            .window_controls(own_buttons)
            .on_close_window(|_, window, cx| close_main(window, cx));
        bar.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .child(img(crate::appicon::mark()).size_5().ml_4().mr_3().flex_none())
                .child(plain(
                    "title-back",
                    "ArrowLeft01Icon",
                    18.,
                    t("common.back"),
                    true,
                    can_back,
                    |_, cx| {
                        nav::back(cx);
                    },
                ))
                .child(plain(
                    "title-forward",
                    "ArrowRight01Icon",
                    18.,
                    t("common.forward"),
                    true,
                    can_forward,
                    |_, cx| {
                        nav::forward(cx);
                    },
                ))
                // The free space between the sides, the window still dragging by it. Measured
                // each frame: the field centres on the window from it (`place`).
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .on_prepaint(move |b, window, _| {
                            let at = (f32::from(b.origin.x), f32::from(b.origin.x + b.size.width));
                            if room.get() != Some(at) {
                                room.set(Some(at));
                                window.refresh();
                            }
                        })
                        .when(folded, |d| {
                            d.gap_1().pl_2().child(home_button(on_home)).child(plain(
                                "title-search-narrow",
                                "Search01Icon",
                                16.,
                                t("dialogs.link.search_or_paste"),
                                true,
                                true,
                                palette::toggle,
                            ))
                        })
                        // Cached: a text field writes to its own state as it draws, which counts as a
                        // change for a view that is not, and built the field again on every frame
                        // anything in the window moved.
                        .when(!folded, |d| {
                            d.child(
                                AnyView::from(search)
                                    .cached(StyleRefinement::default().size_full()),
                            )
                        }),
                )
                .child(super::bell::button_with_card(window, cx))
                .child(together::title_button(cx))
                .child(div().flex_none().pl_0p5().child(account::control(cx))),
        )
    }
}
