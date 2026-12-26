//! Home's Shortcuts (`Shortcuts.svelte`, `ShortcutPicker.svelte`, redrawn for the native Home):
//! the grid the listener keeps at the top of Home, the picker that fills it, and the menu entry
//! that pins anything to it. The list itself lives in `topify_core::shortcuts`.
//!
//! Beyond the web's grid: each tile carries its cover's colour into the tile, so the grid reads as
//! the listener's music and not as grey boxes; the tile of what plays says so; a drag parts the
//! tiles where it would land instead of drawing a bar, and every change of order glides; an empty
//! grid offers a row of the listener's own music to pin with one click, where the web drew an
//! empty dashed box; the picker takes albums, artists and what played lately as well as
//! playlists, and takes a shortcut back out; a full grid refuses, never drops a tile on its own.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    div, img, prelude::*, px, uniform_list, AnyElement, App, Context, Div, DragMoveEvent,
    ElementId, Entity, FontWeight, Global, Hsla, MouseButton, Pixels, SharedString, Stateful,
    Subscription, Window,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Icon, WindowExt as _};
use innertube::{BrowseItem, SongItem};
use topify_core::shortcuts::{self as store, Added};
use topify_core::state::{AppState, ON_REPEAT_ID};
use topify_core::writes::LIKED_MUSIC_ID;

use super::hover::{self, Draw, Look};
use super::tracks::Hi;
use super::widgets::{cover, cover_src, icon};
use super::{cards, motion, nav, toast};
use crate::i18n::t;
use crate::model::{hidden, Library};
use crate::theme;

/// A tile's height; the cover fills it at the tile's left.
const TILE_H: f32 = 56.;
/// The grid is two tiles across, four on a page this wide.
const FOUR: f32 = 1000.;
const GAP: f32 = 8.;
/// The tiles the grid shows: what the listener pinned, then what played lately.
const TILES: usize = 8;
/// The page's side margin (`cards::PAD`).
const PAD: f32 = 24.;
/// The picker's rows.
const ROW: f32 = 56.;

pub struct Shortcuts {
    pub items: Vec<BrowseItem>,
    /// The tile a drag holds, and the slot it would land in.
    drag: Option<(String, usize)>,
}

pub(super) struct Model(Entity<Shortcuts>);

impl Global for Model {}

pub(super) fn init(state: &AppState, cx: &mut App) {
    let items = store::list(&state.db);
    let model = cx.new(|_| Shortcuts { items, drag: None });
    cx.set_global(Model(model));
}

/// The grid's cards changed in the database (a fresh cover link).
pub(super) fn reread(cx: &mut App) {
    let items = store::list(&nav::state(cx).db);
    model(cx).update(cx, |s, cx| {
        s.items = items;
        cx.notify();
    });
}

pub(super) fn model(cx: &App) -> Entity<Shortcuts> {
    cx.global::<Model>().0.clone()
}

/// Whether `id` is pinned.
pub(super) fn has(id: &str, cx: &App) -> bool {
    model(cx).read(cx).items.iter().any(|i| i.id == id)
}

impl Shortcuts {
    /// The ids in the order the grid draws them: a drag's tile already in the slot it would take.
    fn order(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.items.iter().map(|i| i.id.clone()).collect();
        if let Some((id, slot)) = &self.drag {
            if let Some(at) = ids.iter().position(|i| i == id) {
                let held = ids.remove(at);
                ids.insert((*slot).min(ids.len()), held);
            }
        }
        ids
    }

    /// The list again from the store, the tiles gliding to their new places.
    fn reload(&mut self, st: &AppState, cx: &mut Context<Self>) {
        glide_now();
        self.items = store::list(&st.db);
        self.drag = None;
        cx.notify();
    }

    /// A drag moved over slot `slot`.
    fn drag_to(&mut self, slot: usize, cx: &mut Context<Self>) {
        let Some((_, at)) = &mut self.drag else { return };
        if *at != slot {
            glide_now();
            *at = slot;
            cx.notify();
        }
    }

    /// The drag let go over the grid: the order it showed is kept.
    fn drop_here(&mut self, st: &AppState, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        let ids = self.order();
        store::arrange(&st.db, &ids);
        self.items.sort_by_key(|i| ids.iter().position(|id| *id == i.id));
        self.drag = None;
        cx.notify();
    }

    /// The drag went nowhere: the tiles glide back.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            glide_now();
            cx.notify();
        }
    }
}

/// Pins `item`, saying how it went. `quiet`: the picker's ticks say it already.
fn pin(item: &BrowseItem, quiet: bool, cx: &mut App) {
    let st = nav::state(cx);
    let got = store::add(&st.db, item);
    if got == Added::Added {
        model(cx).update(cx, |s, cx| s.reload(&st, cx));
    }
    match got {
        Added::Full => toast::info(cx, t("toasts.shortcuts_full")),
        _ if quiet => {}
        Added::Added => toast::success(cx, t("toasts.added_to_shortcuts")),
        Added::Already => toast::info(cx, t("toasts.already_in_shortcuts")),
    }
}

fn unpin(id: &str, quiet: bool, cx: &mut App) {
    let st = nav::state(cx);
    store::remove(&st.db, id);
    model(cx).update(cx, |s, cx| s.reload(&st, cx));
    if !quiet {
        toast::success(cx, t("toasts.removed_from_shortcuts"));
    }
}

/// "Add to shortcuts", or "Remove from shortcuts" for one already there: in every card's, page's
/// and track's menu (`ItemMenu`, `TrackMenu`, `PlaylistMenu`).
pub(super) fn menu_entry(menu: PopupMenu, item: &BrowseItem, cx: &App) -> PopupMenu {
    let pinned = has(&item.id, cx);
    let (label, mark) = match pinned {
        false => ("player.add_to_shortcuts", "DashboardSquareAddIcon"),
        true => ("home.remove_shortcut", "DashboardSquareRemoveIcon"),
    };
    let it = item.clone();
    menu.item(PopupMenuItem::new(t(label)).icon(Icon::new(Hi(mark))).on_click(
        move |_, _, cx: &mut App| match pinned {
            true => unpin(&it.id, false, cx),
            false => pin(&it, false, cx),
        },
    ))
}

thread_local! {
    /// The tiles' glide (`animate:flip` in the web): where each was drawn last, where each set off
    /// from when the order last changed, and when. Kept beside the page, not in it: the page draws
    /// it, the model only says when it moves (D42).
    static GLIDE: RefCell<Glide> = RefCell::default();
}

#[derive(Default)]
struct Glide {
    drawn: HashMap<String, (f32, f32)>,
    from: HashMap<String, (f32, f32)>,
    since: Option<Instant>,
}

/// The order is about to change: every tile sets off from where it is drawn now.
fn glide_now() {
    GLIDE.with_borrow_mut(|g| {
        g.from = g.drawn.clone();
        g.since = Some(Instant::now());
    });
}

/// How many columns of tiles go across `width`.
fn columns(width: f32) -> usize {
    if width >= FOUR {
        4
    } else {
        2
    }
}

/// Where tile `i` of a grid `cols` across, tiles `w` wide, sits.
fn place(i: usize, cols: usize, w: f32) -> (f32, f32) {
    ((i % cols) as f32 * (w + GAP), (i / cols) as f32 * (TILE_H + GAP))
}

/// The slot under a point `(x, y)` in the grid, for a drag over `n` tiles. A gap belongs to the
/// slot it leads into, so the slot never flickers as the pointer crosses one.
fn slot_at(x: f32, y: f32, cols: usize, w: f32, n: usize) -> usize {
    let col = ((x + GAP / 2.) / (w + GAP)).floor().clamp(0., cols as f32 - 1.) as usize;
    let row = ((y + GAP / 2.) / (TILE_H + GAP)).floor().max(0.) as usize;
    (row * cols + col).min(n.saturating_sub(1))
}

/// The card as the library has it now: a playlist renamed or grown since it was pinned shows its
/// new name and cover (`freshen`, #67). Anything else keeps the card it was pinned as.
fn fresh(item: &BrowseItem, lib: &Library) -> BrowseItem {
    let Some(row) = lib.playlists.iter().chain(&lib.albums).find(|i| i.id == item.id) else {
        return item.clone();
    };
    BrowseItem {
        title: row.title.clone(),
        subtitle: row.subtitle.clone().or_else(|| item.subtitle.clone()),
        thumbnail: row.thumbnail.clone().or_else(|| item.thumbnail.clone()),
        ..item.clone()
    }
}

/// What fills the grid after the pins, `n` at most: Liked Music, then what played lately (`pool`),
/// On Repeat, and the library's other playlists; never what is pinned already.
fn suggestions(
    pool: &[BrowseItem],
    items: &[BrowseItem],
    lib: &Library,
    n: usize,
) -> Vec<BrowseItem> {
    let liked = lib.playlists.iter().filter(|p| p.id == LIKED_MUSIC_ID);
    let repeat = lib.playlists.iter().filter(|p| p.id == ON_REPEAT_ID);
    let rest = lib.playlists.iter().filter(|p| p.id != LIKED_MUSIC_ID && p.id != ON_REPEAT_ID);
    let mut out: Vec<BrowseItem> = Vec::new();
    for i in liked.chain(pool).chain(repeat).chain(rest) {
        if out.len() >= n {
            break;
        }
        if !hidden(&i.id) && !items.iter().chain(&out).any(|o| o.id == i.id) {
            out.push(i.clone());
        }
    }
    out
}

/// Whether the tile holds what plays: the album the song is from (`cards::NOW`), or the playlist
/// the queue plays from (`from`, the sidebar's mark).
fn plays(item: &BrowseItem, from: Option<&str>) -> bool {
    let bare = |id: &str| id.strip_prefix("VL").unwrap_or(id).to_owned();
    cards::playing(item)
        || (item.kind == "playlist" && from.is_some_and(|f| bare(f) == bare(&item.id)))
}

/// What a drag carries: the tile's id, and the song the ghost draws (`queue::Ghost`).
#[derive(Clone)]
struct Pin {
    id: String,
    song: SongItem,
}

/// The tiles at the top of Home: the pins, then what played lately (`pool`) up to [`TILES`]; none
/// with nothing to show. `from`: the playlist the queue plays from.
pub(super) fn section(
    pool: &[BrowseItem],
    from: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Div> {
    let width = super::detail::page_width(window, cx) - 2. * PAD;
    let cols = columns(width);
    let w = ((width - GAP * (cols - 1) as f32) / cols as f32).floor();
    let model = model(cx);
    let lib = cx.global::<nav::Ui>().library.clone();
    let (items, order, dragged) = {
        let s = model.read(cx);
        let lib = lib.read(cx);
        let items: Vec<BrowseItem> =
            s.items.iter().filter(|i| !hidden(&i.id)).map(|i| fresh(i, lib)).collect();
        (items, s.order(), s.drag.as_ref().map(|d| d.0.clone()))
    };
    let shown: Vec<BrowseItem> =
        order.iter().filter_map(|id| items.iter().find(|i| i.id == *id).cloned()).collect();
    let extra = {
        let lib = lib.read(cx);
        let more = suggestions(pool, &items, lib, TILES.saturating_sub(items.len()));
        more.iter().map(|i| fresh(i, lib)).collect::<Vec<_>>()
    };
    if shown.is_empty() && extra.is_empty() {
        return None;
    }
    let body = grid(&shown, &extra, dragged.as_deref(), from, (cols, w, width), model, window, cx);
    Some(div().w_full().px_6().child(body))
}

/// The pins and the rest after them, each placed by hand so a change of order can glide.
#[allow(clippy::too_many_arguments)]
fn grid(
    shown: &[BrowseItem],
    extra: &[BrowseItem],
    dragged: Option<&str>,
    from: Option<&str>,
    (cols, w, width): (usize, f32, f32),
    model: Entity<Shortcuts>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let total = shown.len() + extra.len();
    let rows = total.div_ceil(cols).max(1);
    let (from_at, since) = GLIDE.with_borrow(|g| (g.from.clone(), g.since));
    let p = match since {
        Some(s) if !motion::still(cx) => {
            (s.elapsed().as_secs_f32() / motion::normal(cx).as_secs_f32()).min(1.)
        }
        _ => 1.,
    };
    if p < 1. {
        window.request_animation_frame();
    } else if since.is_some() {
        GLIDE.with_borrow_mut(|g| g.since = None);
    }
    let e = motion::moving(cx).sample(p);
    let arrive = motion::enter(cx).sample(p);
    let mut drawn = HashMap::new();
    let mut cells: Vec<AnyElement> = Vec::with_capacity(total);
    let n = shown.len();
    for (i, item) in shown.iter().chain(extra).enumerate() {
        let (tx, ty) = place(i, cols, w);
        let start = since.and_then(|_| from_at.get(&item.id).copied());
        let (x, y) = match start {
            Some((fx, fy)) => (motion::lerp(fx, tx, e), motion::lerp(fy, ty, e)),
            None => (tx, ty),
        };
        drawn.insert(item.id.clone(), (x, y));
        // Something new on the grid fades in where it lands; what moved glides there.
        let fade = if since.is_some() && start.is_none() { arrive } else { 1. };
        let id = SharedString::from(format!("shortcut-{}", item.id));
        let el = if i >= n {
            filler(item, w, plays(item, from), id.into(), cx)
        } else if dragged == Some(item.id.as_str()) {
            // Where the held tile would land: its shape, faint and inert, unseen by the hover layer.
            div()
                .opacity(0.35)
                .child(face(item, w, &id.into(), Look::REST, false, false, cx))
                .into_any_element()
        } else {
            tile(item, w, i, plays(item, from), id.into(), model.clone(), cx)
        };
        cells.push(
            div().absolute().left(px(x)).top(px(y)).opacity(fade).child(el).into_any_element(),
        );
    }
    GLIDE.with_borrow_mut(|g| g.drawn = drawn);
    let st = nav::state(cx);
    let (over, dropped, out) = (model.clone(), model.clone(), model);
    div()
        .id("shortcuts-grid")
        .relative()
        .w(px(width))
        .h(px(rows as f32 * TILE_H + (rows - 1) as f32 * GAP))
        .on_drag_move(move |ev: &DragMoveEvent<Pin>, _, cx| {
            let (pos, b) = (ev.event.position, ev.bounds);
            if b.contains(&pos) {
                let (x, y) = (f32::from(pos.x - b.left()), f32::from(pos.y - b.top()));
                let slot = slot_at(x, y, cols, w, n);
                over.update(cx, |s, cx| s.drag_to(slot, cx));
            }
        })
        .on_drop(move |_: &Pin, _, cx| dropped.update(cx, |s, cx| s.drop_here(&st, cx)))
        // Let go outside the grid, or the drop went nowhere: the tiles go back.
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| out.update(cx, |s, cx| s.cancel(cx)))
        .children(cells)
        .into_any_element()
}

/// A shortcut on the page: it opens on a click, its cover plays, it drags to a new place, and the
/// hover layer draws it lit (D24).
#[allow(clippy::too_many_arguments)]
fn tile(
    item: &BrowseItem,
    w: f32,
    at: usize,
    on: bool,
    id: ElementId,
    model: Entity<Shortcuts>,
    cx: &App,
) -> AnyElement {
    let (copy, key) = (item.clone(), id.clone());
    let draw: Draw =
        Rc::new(move |look, _, cx| face(&copy, w, &key, look, false, on, cx).into_any_element());
    let menu = item.clone();
    let held = Pin {
        id: item.id.clone(),
        song: SongItem {
            title: item.title.clone(),
            thumbnail: item.thumbnail.clone(),
            ..Default::default()
        },
    };
    let el = face(item, w, &id, Look::REST, true, on, cx).on_drag(held, move |p, grab, _, cx| {
        let id = p.id.clone();
        model.update(cx, |s, cx| {
            s.drag = Some((id, at));
            cx.notify();
        });
        cx.new(|_| super::queue::Ghost { song: p.song.clone(), grab })
    });
    hover::report(el, id, draw)
        .context_menu(move |m, window, cx| cards::item_menu(m, &menu, window, cx))
        .into_any_element()
}

/// A tile the listener did not pin: the same, but it does not drag; its menu pins it.
fn filler(item: &BrowseItem, w: f32, on: bool, id: ElementId, cx: &App) -> AnyElement {
    let (copy, key, menu) = (item.clone(), id.clone(), item.clone());
    let draw: Draw =
        Rc::new(move |look, _, cx| face(&copy, w, &key, look, false, on, cx).into_any_element());
    hover::report(face(item, w, &id, Look::REST, true, on, cx), id, draw)
        .context_menu(move |m, window, cx| cards::item_menu(m, &menu, window, cx))
        .into_any_element()
}

/// A tile at `look`: the cover at its left end, the name, and under the pointer its round Play at
/// the right. `live` is the page's tile, taking the clicks; otherwise the hover layer's copy, opaque
/// and inert.
fn face(
    item: &BrowseItem,
    w: f32,
    id: &ElementId,
    look: Look,
    live: bool,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    const PLAY: f32 = 36.;
    let theme = cx.theme();
    let (bg, fg, primary) = (theme.background, theme.foreground, theme.primary);
    // Material You's tile (`[data-pick-tile]`, D130): 16px round on the card, the popover under
    // the pointer.
    let material = theme::extra(cx).material;
    let radius = if material { px(16.) } else { theme::radius_md() };
    let tint = if material {
        motion::mix(theme::extra(cx).card, theme.popover, look.t)
    } else {
        fg.opacity(0.08 + 0.08 * look.t)
    };
    let round = item.kind == "artist";
    let side = if round { TILE_H - 12. } else { TILE_H };
    let art = art(item, side, if round { px(side / 2.) } else { radius }, round, cx);
    let spot =
        div().absolute().right_2().top(px((TILE_H - PLAY) / 2.)).size(px(PLAY)).rounded_full();
    // An artist opens, as its card does.
    let play = (!round).then(|| match live {
        true => {
            let (it, card) = (item.clone(), id.clone());
            spot.id(SharedString::from(format!("{id}-play")))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    if !hover::held(cx, &card) {
                        cards::play_item(&it, false, Some(card.clone()), cx)
                    }
                })
                .into_any_element()
        }
        false => {
            let ink = theme.primary_foreground;
            let mark = match look.busy {
                Some(since) => {
                    motion::loader(since, 24., ink, motion::still(cx)).into_any_element()
                }
                None => icon("PlayIcon").size(px(16.)).text_color(ink).into_any_element(),
            };
            motion::reveal(
                spot.bg(primary).shadow_lg().flex().items_center().justify_center().child(mark),
                look.play.max(look.busy.map_or(0., |_| 1.)),
            )
            .into_any_element()
        }
    });
    let open = item.clone();
    div()
        .id(id.clone())
        .relative()
        .w(px(w))
        .h(px(TILE_H))
        .flex()
        .items_center()
        .gap_3()
        .rounded(radius)
        // Opaque over the tile it covers; over Home's header light the layer paints the base (D24).
        .when(!live && !hover::under(), |d| d.bg(bg))
        .when(live, |d| d.cursor_pointer().on_click(move |_, _, cx| cards::open_item(&open, cx)))
        .child(div().absolute().inset_0().rounded(radius).bg(tint))
        .child(div().relative().flex_none().when(round, |d| d.ml_1p5()).child(art))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .pr(px(PLAY + 12.))
                .text_sm()
                .line_height(px(18.))
                .line_clamp(2)
                .text_ellipsis()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { primary } else { fg })
                .child(item.title.clone()),
        )
        .children(play)
}

/// A tile's picture: flush with the tile's left corners, a circle for an artist, On Repeat's mark
/// on the primary's wash, the cover cache's placeholder until the cover loads or when it has none.
fn art(item: &BrowseItem, side: f32, radius: Pixels, round: bool, cx: &App) -> AnyElement {
    let primary = cx.theme().button_primary;
    if item.id == ON_REPEAT_ID {
        return div()
            .size(px(side))
            .rounded_l(radius)
            .bg(cx.theme().background.blend(primary.opacity(0.12)))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("ListRestartIcon").size(px(24.)).text_color(primary))
            .into_any_element();
    }
    let song = SongItem { thumbnail: item.thumbnail.clone(), ..Default::default() };
    if round {
        return cover(&song, side, radius, 120, cx);
    }
    let (bg, fg) = (cx.theme().muted, cx.theme().muted_foreground);
    // The placeholder's logo, square on the right where the tile goes on.
    let none = move || placeholder(px(side), px(0.), bg, fg).rounded_l(radius).into_any_element();
    let Some(src) = cover_src(&song, 120) else { return none() };
    img(src)
        .size(px(side))
        .aspect_ratio(1.)
        .flex_none()
        .rounded_l(radius)
        .object_fit(gpui::ObjectFit::Cover)
        .with_fallback(none)
        .into_any_element()
}

/// The cover cache's placeholder (`widgets::placeholder`) from colours, for a fallback that runs
/// with no `App` at hand.
fn placeholder(side: Pixels, radius: Pixels, bg: Hsla, fg: Hsla) -> Div {
    div()
        .size(side)
        .flex_none()
        .rounded(radius)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .child(icon("LogoMark").size(side * 0.75).text_color(fg.opacity(0.2)))
}

/// The picker (`ShortcutPicker.svelte`): the library's playlists, what played lately, then its
/// albums and artists, filtered as you type. A row pins or unpins at once and the dialog stays
/// open, so several go in together; the grid behind it fills as they do.
pub(super) fn open_picker(window: &mut Window, cx: &mut App) {
    let picker = cx.new(|cx| Picker::new(window, cx));
    window.open_dialog(cx, move |dialog, window, cx| {
        super::widgets::dialog(dialog, window, cx)
            .title(t("home.add_shortcut"))
            .w(px(420.))
            .child(picker.clone())
    });
}

struct Picker {
    input: Entity<InputState>,
    /// What played lately, read once as the picker opened.
    recents: Vec<BrowseItem>,
    /// What the filter lets through, as last drawn.
    shown: Vec<BrowseItem>,
    _subs: Vec<Subscription>,
}

impl Picker {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("common.filter_library")));
        let st = nav::state(cx);
        let library = cx.global::<nav::Ui>().library.clone();
        // The albums and artists load with the Library page; a picker opened first asks for them.
        library.update(cx, |l, cx| {
            if !l.loaded && !l.loading {
                l.load(&st, cx);
            }
            if st.it.is_logged_in() && !l.extras_loaded {
                l.load_extras(&st, cx);
            }
        });
        let pins = model(cx);
        let _subs = vec![
            cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.observe(&library, |_, _, cx| cx.notify()),
            cx.observe(&pins, |_, _, cx| cx.notify()),
        ];
        // The dialog takes the focus as it opens: the field takes it back after (lessons).
        cx.defer_in(window, |this, window, cx| {
            this.input.update(cx, |i, cx| i.focus(window, cx));
        });
        let recents = topify_core::recents::list(&st.db);
        Picker { input, recents, shown: Vec::new(), _subs }
    }

    fn row(&self, i: usize, item: BrowseItem, pinned: bool) -> AnyElement {
        motion::hovered(("shortcut-pick", i), move |h, _, cx| {
            let theme = cx.theme();
            let (fg, muted, primary) =
                (theme.foreground, theme.muted_foreground, theme.button_primary);
            let round = item.kind == "artist";
            let radius = if round { px(20.) } else { theme::radius_md() };
            let song = SongItem { thumbnail: item.thumbnail.clone(), ..Default::default() };
            let mark = match pinned {
                true => icon("Tick02Icon").size(px(16.)).text_color(primary),
                false => icon("Add01Icon").size(px(16.)).text_color(motion::mix(muted, fg, h.t)),
            };
            let it = item.clone();
            let row = div()
                .id(("shortcut-pick", i))
                .w_full()
                .h(px(ROW))
                .p_2()
                .flex()
                .items_center()
                .gap_3()
                .rounded(theme::radius_md())
                .cursor_pointer()
                .when(h.t > 0., |d| d.bg(theme.accent.opacity(h.t)))
                .child(cover(&song, 40., radius, 96, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .when(pinned, |d| d.text_color(primary))
                                .child(item.title.clone()),
                        )
                        .children(item.subtitle.clone().filter(|s| !s.is_empty()).map(|s| {
                            div().min_w_0().truncate().text_xs().text_color(muted).child(s)
                        })),
                )
                .child(div().flex_none().pr_1().child(mark))
                .on_click(move |_, _, cx| match pinned {
                    true => unpin(&it.id, true, cx),
                    false => pin(&it, true, cx),
                });
            h.track(row).into_any_element()
        })
        .into_any_element()
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let filter = self.input.read(cx).value().trim().to_lowercase();
        let pins = model(cx).read(cx).items.clone();
        let lib = cx.global::<nav::Ui>().library.read(cx);
        let mut all: Vec<BrowseItem> = Vec::new();
        // The shortcuts the library does not hold (a song, an artist pinned from a card) come
        // last, so each can be taken out here too, and unpinning one moves no row above it.
        let listed =
            lib.playlists.iter().chain(&self.recents).chain(&lib.albums).chain(&lib.artists);
        for i in listed.chain(&pins) {
            if !all.iter().any(|a| a.id == i.id) {
                all.push(i.clone());
            }
        }
        all.retain(|i| i.title.to_lowercase().contains(&filter));
        let loading = lib.loading || lib.extras_loading;
        self.shown = all;
        let n = self.shown.len();
        let pinned: Vec<String> = pins.into_iter().map(|i| i.id).collect();
        let list = if n == 0 {
            let note = match (loading, filter.is_empty()) {
                (true, _) => t("common.loading"),
                (false, false) => t("common.nothing_matches"),
                (false, true) => t("library.no_playlists_hint"),
            };
            div().py_6().px_2().text_sm().text_color(muted).child(note).into_any_element()
        } else {
            // Only the rows on screen are built, however big the library.
            uniform_list(
                "shortcut-picks",
                n,
                cx.processor(move |this, range: Range<usize>, _, _| {
                    range
                        .map(|i| {
                            let item = this.shown[i].clone();
                            let on = pinned.contains(&item.id);
                            this.row(i, item, on)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .h(px((n as f32 * ROW).min(400.)))
            .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Input::new(&self.input).rounded(theme::radius_4xl()))
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_drops_columns_as_it_narrows_and_a_drag_lands_on_the_slot_under_it() {
        // The 640 px window's page, a laptop's, a wide screen's.
        assert_eq!((columns(528.), columns(999.), columns(3000.)), (2, 2, 4));
        let w = 200.;
        assert_eq!(place(5, 3, w), (2. * (w + GAP), TILE_H + GAP));
        // On a tile, in the gap before the next one, and past the last tile.
        assert_eq!(slot_at(10., 10., 3, w, 5), 0);
        assert_eq!(slot_at(w + GAP / 2. + 1., 10., 3, w, 5), 1);
        assert_eq!(slot_at(10., TILE_H + GAP + 5., 3, w, 5), 3);
        assert_eq!(slot_at(2. * (w + GAP) + 5., TILE_H + GAP + 5., 3, w, 5), 4);
        assert_eq!(slot_at(-40., -40., 3, w, 5), 0);
    }
}
