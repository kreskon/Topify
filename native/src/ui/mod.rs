//! The window: sidebar, the page or the now-playing view, the queue and lyrics side panels, and
//! the player bar.
//!
//! Every stable region is its own entity drawn through `AnyView::cached`, notified only when its
//! own state changes: GPUI re-renders whatever is not cached on every frame anything asks for, the
//! player bar asks four times a second while playing, and a lyric sweep asks every frame. A cached
//! view is laid out as its own root, so its root element is `size_full()`. A view that animates
//! re-renders its ancestors with it, so those stay cheap: the shell and the now-playing view hold
//! little more than cached children.

mod account;
mod ai;
mod artists;
mod autoscroll;
mod backdrop;
mod backup;
mod bar;
mod bell;
mod cards;
pub mod carry;
mod changelog;
mod chapters;
mod columns;
mod comments;
mod covers;
mod customize;
mod detail;
mod devices;
mod editor;
mod effects;
mod episode;
mod equalizer;
mod folders;
mod frame;
mod grid;
mod history;
mod home;
mod hotkeys;
mod hover;
mod import;
mod invite;
mod karaoke;
mod keys;
mod library;
mod linked;
mod lyrics;
mod mini;
pub mod motion;
pub mod nav;
mod now;
mod osd;
mod output;
mod palette;
mod picker;
mod place;
mod playlists;
mod queue;
mod rating;
mod room;
mod rows;
mod scrollbar;
mod search;
mod select;
mod settings;
mod share;
mod shortcuts;
mod side;
mod sidebar;
mod skeleton;
mod sky;
mod sleep;
mod sort;
mod stats;
mod suggest;
mod takeout;
mod theater;
mod toast;
mod together;
mod topbar;
mod tracks;
mod updates;
mod video;
mod wallpaper;
mod wave;
mod widgets;
mod zoom;

use std::sync::Arc;

use gpui::{
    div, prelude::*, px, relative, AnyView, App, Context, Entity, FocusHandle, Global,
    KeyDownEvent, MouseButton, MouseDownEvent, NavigationDirection, SharedString, StyleRefinement,
    Subscription, TitlebarOptions, Window, WindowHandle, WindowOptions,
};
use gpui_component::{ActiveTheme as _, Root, TitleBar};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedReceiver;
use topify_core::rt;
use topify_core::state::AppState;

use crate::front::Msg;
use crate::i18n::t;
use crate::model::{Library, NowLyrics, Playback, Queue};
pub use bar::PlayerBar;
use detail::DetailPage;
use grid::GridPage;
use history::HistoryPage;
use home::HomePage;
use library::LibraryPage;
pub use lyrics::{CoverLyric, LyricsView};
use nav::{Nav, Page, Ui};
pub use now::NowPlaying;
pub use queue::QueueList;
pub use search::SearchPage;
use stats::StatsPage;
use widgets::*;

/// The room the page has. Where the app draws its own frame (KDE, GNOME) `viewport_size()` also
/// counts the clear margin its shadow is drawn in, 20 px a side, which nothing may be laid out in
/// (#1075). The mini player's window has no such frame and reads the viewport.
pub(crate) fn page_size(window: &Window) -> gpui::Size<gpui::Pixels> {
    let vp = window.viewport_size();
    if window.client_inset().is_none() {
        return vp;
    }
    let edge = gpui_component::window_paddings(window);
    gpui::size(vp.width - edge.left - edge.right, vp.height - edge.top - edge.bottom)
}

pub fn open(state: Arc<AppState>, mut rx: UnboundedReceiver<Msg>, cx: &mut App) -> bool {
    // What happened before the window listened, then only what changes after: drop the events
    // already queued, since the snapshot is at least as new as each of them. A link handed in
    // before the window existed is no snapshot, and is kept until the shell is up: the native
    // shape of the Tauri app's `LAUNCH_ARGS` (#348).
    let mut handed: Vec<Vec<String>> = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        if let Msg::OpenLink(args) = msg {
            handed.push(args);
        }
    }
    let (pb, q) =
        rt::block_on(async { (state.playback_snapshot().await, state.queue_snapshot().await) });
    let playback = cx.new(|_| Playback::from_snapshot(&pb));
    let queue = cx.new(|_| Queue::from_snapshot(&q));
    let lyrics = cx.new(|_| NowLyrics::default());
    let library = cx.new(|_| {
        let mut l = Library { saved: topify_core::saved::list(&state.db), ..Default::default() };
        l.merge_saved();
        l
    });
    library.update(cx, |l, cx| l.load(&state, cx));

    wallpaper::init(&state, cx);
    crate::theme::apply_saved(&state.db, cx);
    let nav = nav::new_nav(cx);
    let panels = cx.new(|_| Panels::load(&state.db));
    crate::model::load_hidden(&state.db);
    let hover = cx.new(|_| hover::HoverLayer::new());
    cx.set_global(Ui {
        state: state.clone(),
        playback: playback.clone(),
        queue: queue.clone(),
        library: library.clone(),
        lyrics: lyrics.clone(),
        nav,
        panels,
        hover,
        shell: None,
    });
    cx.set_global(rating::Ratings::load(&state.db));
    let account = account::init(cx);
    together::init(cx);
    devices::init(cx);
    linked::init(cx);
    sleep::init(cx);
    output::init(&state, cx);
    episode::init(&state, cx);
    chapters::init(&playback, cx);
    equalizer::init(cx);
    rows::init(cx);
    karaoke::init(&state, cx);
    topbar::init(&state, cx);
    updates::init(&state, cx);
    backup::init(&state, cx);
    bell::init(&state, &library, cx);
    shortcuts::init(&state, cx);
    folders::init(&state, cx);
    hotkeys::init(&state, cx);
    keys::load(&state, cx);
    zoom::init(cx);

    let models = Models {
        playback: playback.clone(),
        queue: queue.clone(),
        lyrics: lyrics.clone(),
        library: library.clone(),
    };
    let (st, pb, q) = (state.clone(), playback.clone(), queue.clone());
    let video: First = Box::new(move |window, cx| video::init(&st, &pb, &q, window, cx));
    let hidden = start_hidden(&state);
    if hidden {
        // As if ✕ had closed it into the tray: the first `show_main` makes it, there.
        cx.set_global(Main { window: None, models, tray: true, first: Some(video), _shell: None });
        wait_for_tray(cx);
    } else {
        let window = main_window(models, video, cx).expect("could not open the window");
        // In every log, for a report that says the app is slow to open.
        let _ = window.update(cx, |_, window, _| {
            window.on_next_frame(|_, _| {
                let ms = crate::uptime().map(|t| t.as_millis() as u64);
                tracing::info!(ms, "window up");
            })
        });
        first_shown(window, cx);
    }

    // A link the app was started with, once there is a shell to open it in.
    for args in handed {
        open_link_args(args, cx);
    }

    crate::probe::watch(cx);
    // Closing the main window quits, and quitting saves where the song was. Not when the mini
    // player or the tray stands in for it (`Main::window` is `None` then), nor when the mini player
    // closes. GPUI's own rule, quit on the last window, would end the app in the tray.
    cx.set_quit_mode(gpui::QuitMode::Explicit);
    cx.on_window_closed(|cx, id| {
        if cx.global::<Main>().window.is_some_and(|w| w.window_id() == id) {
            cx.quit()
        }
    })
    .detach();
    let st = state.clone();
    cx.on_app_quit(move |cx| {
        place::keep_main(cx);
        st.flush_position();
        async {}
    })
    .detach();

    cx.spawn(async move |cx| {
        while let Some(msg) = rx.recv().await {
            cx.update(|cx| match msg {
                Msg::Raise => show_main(cx),
                Msg::OpenLink(args) => open_link_args(args, cx),
                Msg::Hotkey(news) => hotkeys::on_news(news, cx),
                Msg::Notify { title, artists, even_focused } => {
                    crate::notify::track_changed(&title, &artists, even_focused, cx)
                }
                Msg::Quit => cx.quit(),
                // The relaunch waits for this process to end, so it finds the single-instance
                // name free.
                Msg::Restart => cx.restart(),
                Msg::TrayMenu => crate::tray::sync(),
                Msg::Event(name, json) => {
                    let v: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
                    playback.update(cx, |p, cx| {
                        if p.apply(&name, &v) {
                            if name == "position" {
                                cx.emit(crate::model::Tick)
                            } else {
                                cx.notify()
                            }
                        }
                    });
                    queue.update(cx, |q, cx| {
                        if q.apply(&name, &v) {
                            cx.notify()
                        }
                    });
                    // The web UI toasts both (`player.svelte.ts`): a track that failed, and one it
                    // skipped because it could not play. A playlist cover that stayed on this
                    // machine says so too.
                    match (name.as_str(), v["message"].as_str()) {
                        ("playback-error" | "cover-error", Some(m)) => toast::error(cx, m),
                        ("playback-notice", Some(m)) => toast::notice(cx, m),
                        _ => {}
                    }
                    // Someone signed in, out or switched: the library, the likes and every page are
                    // the new account's (`onAuthChanged`).
                    if name == "auth-changed" {
                        account.update(cx, |a, cx| a.changed(cx));
                        library.update(cx, |l, cx| {
                            *l = Library::default();
                            l.load(&state, cx);
                        });
                        cx.set_global(rating::Ratings::load(&state.db));
                    }
                    // No video model until the first window: a start in the tray makes it later.
                    // shortcut: a video that fails before that window is not marked failed;
                    // keep such events in `Main` if its stage is ever seen waiting.
                    let videos = cx.try_global::<video::Handle>().map(|h| h.videos.clone());
                    if let Some(videos) = videos.filter(|_| name.starts_with("video-")) {
                        video::on_event(&videos, &name, v.as_str(), cx);
                    }
                    if name == "rating" {
                        if let Some(id) = v["videoId"].as_str() {
                            rating::Ratings::forget(id, cx);
                        }
                    }
                    settings::scrobbling_event(&name, &v, cx);
                    together::on_event(&name, &v, cx);
                    devices::on_event(&name, &v, cx);
                    linked::on_event(&name, &v, cx);
                    sleep::on_event(&name, &v, cx);
                    output::on_event(&name, cx);
                    karaoke::on_event(&name, &v, cx);
                    topbar::on_event(&name, &v, cx);
                    import::on_event(&name, &v, cx);
                    backup::on_event(&name, &v, cx);
                    if name == topify_core::aifilter::CHANGED {
                        ai::changed(cx);
                    }
                    if name == "lyrics-updated" {
                        if let Some(now) = playback.read(cx).now.clone() {
                            if v.as_str() == Some(now.video_id.as_str()) {
                                lyrics.update(cx, |l, cx| l.refresh(&state, &now, cx));
                            }
                        }
                    }
                }
            });
        }
    })
    .detach();
    !hidden
}

/// What the main window's first opening does before its views are made (the video output, which
/// needs a window), kept in [`Main`] while the app starts in the tray.
type First = Box<dyn FnOnce(&mut Window, &mut App)>;

/// After the first main window opened: a sign-in left waiting for its channel when the app last
/// closed. Untyped, as in `toast::show`: a dialog opened in a typed handle's update reads the held
/// root.
fn first_shown(window: WindowHandle<Root>, cx: &mut App) {
    let main = gpui::AnyWindowHandle::from(window);
    let _ = main.update(cx, |_, window, cx| account::want_channel(window, cx));
}

/// Stay in the tray: the system started the app at login and Settings ▸ General ▸ Launch to tray
/// on startup is on (D117). Opening the app any other way always shows the window.
fn start_hidden(state: &AppState) -> bool {
    crate::autostart::at_login()
        && state.db.get_setting("start_minimized").as_deref() == Some("true")
}

/// Started in the tray, which needs an icon to come back from. On macOS the Dock is always one. A
/// Linux bar that starts after the app at login registers the icon a moment later, so this waits
/// for it a while; with no icon by then, the window opens, rather than leave the app running with
/// no way back but a second launch (#232).
fn wait_for_tray(cx: &mut App) {
    if cfg!(target_os = "macos") {
        return;
    }
    cx.spawn(async move |cx| {
        for _ in 0..50 {
            if crate::tray::available() {
                return;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(200)).await;
        }
        tracing::warn!("tray: no icon 10 s after a hidden start; showing the window");
        // Unless it came back meanwhile (a second launch, the Dock): no need to pull it forward.
        cx.update(|cx| {
            if cx.global::<Main>().tray {
                show_main(cx)
            }
        });
    })
    .detach();
}

/// Run an engine call on its runtime; the result comes back as an event.
pub(super) fn engine(
    state: &Arc<AppState>,
    f: impl FnOnce(Arc<AppState>) -> BoxFuture + Send + 'static,
) {
    let st = state.clone();
    rt::spawn(async move { f(st).await });
}

pub(super) type BoxFuture = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

/// Open the main window over the app's models, `init` running in it before its views are made.
/// The mini player closes it and builds it again: GPUI cannot hide a window, and Hyprland and sway
/// ignore a minimize. The pages are made again too (their subscriptions die with their window), on
/// the page the app was on, since where it is lives in the `Nav` global.
fn main_window(
    models: Models,
    init: impl FnOnce(&mut Window, &mut App),
    cx: &mut App,
) -> anyhow::Result<WindowHandle<Root>> {
    let system = system_frame(&nav::state(cx).db);
    let (bounds, display_id) = place::opening(cx);
    let options = WindowOptions {
        window_bounds: Some(bounds),
        display_id,
        titlebar: Some(TitlebarOptions {
            title: Some(crate::APP_NAME.into()),
            // Windows draws its own caption only when this is off (Use system title bar).
            appears_transparent: !system,
            ..TitleBar::title_bar_options()
        }),
        // The app draws its own titlebar, as the Tauri app does (`decorations: false`), unless
        // Settings hands the frame to the desktop. A compositor that insists on drawing one, or
        // grants it, gets the kit's bar without window buttons; one that refuses it (GNOME) keeps
        // the app's.
        window_decorations: Some(if system {
            gpui::WindowDecorations::Server
        } else {
            gpui::WindowDecorations::Client
        }),
        app_id: Some(crate::APP_ID.into()),
        // The app's hard floor (#703), in the window's own pixels: the zoom grows it on screen.
        window_min_size: Some(zoom::FLOOR),
        // GPUI caps an unfocused window at 30 fps; lyrics and video watched beside another app
        // (or on a second monitor) must keep the display's rate (D101).
        inactive_frame_interval: None,
        ..TitleBar::window_options()
    };
    let mut made = None;
    let keep = models.clone();
    let window = cx.open_window_sync(options, |window, cx| {
        // Before anything lays out, so the first frame is drawn at the size the screen allows.
        zoom::apply(window, cx);
        init(window, cx);
        // Every main window, since the tray and the mini player build it again.
        #[cfg(windows)]
        crate::taskbar::attach(window, nav::state(cx));
        crate::appicon::dress(window);
        // ✕ from the desktop (a WM shortcut, a compositor's own frame).
        window.on_window_should_close(cx, |window, cx| {
            close_main(window, cx);
            false
        });
        let shell = cx.new(|cx| Shell::new(models, window, cx));
        cx.global_mut::<Ui>().shell = Some(shell.downgrade());
        made = Some(shell.clone());
        let focus = shell.read(cx).focus.clone();
        window.focus(&focus, cx);
        cx.new(|cx| Root::new(shell, window, cx))
    })?;
    // GPUI asks for a maximized window before it is on screen, which X11 passes over.
    if cx.compositor_name() == "X11" && matches!(bounds, gpui::WindowBounds::Maximized(_)) {
        let _ = window.update(cx, |_, window, _| window.zoom_window());
    }
    if let Some(shell) = made {
        let keys = keys::init(shell.downgrade(), cx);
        let shell = Some((shell, keys));
        let main =
            Main { window: Some(window), models: keep, tray: false, first: None, _shell: shell };
        cx.set_global(main);
        // A device's share question that came while there was no window to ask in.
        devices::reask(cx);
    }
    Ok(window)
}

/// ✕ on the main window, from its titlebar or the desktop: into the tray while an icon is showing
/// and Settings allows it (`close_to_tray`, on unless turned off), on macOS into the Dock's keeping
/// always (no tray there, and a Mac ✕ closes the window, never the app: Cmd+Q quits), otherwise
/// quit. GPUI cannot hide a window, so it closes, and [`show_main`] opens it again where it was, on
/// the same page, as after the mini player. Its pages go with it, and their pictures: nothing draws
/// them there.
pub(crate) fn close_main(window: &mut Window, cx: &mut App) {
    let hide = cfg!(target_os = "macos")
        || (crate::tray::available()
            && nav::state(cx).db.get_setting("close_to_tray").as_deref() != Some("false"));
    if !hide {
        cx.quit();
        return;
    }
    stash_main(window, cx);
}

/// Close the main window and keep where it was, for [`show_main`] to open it again there.
fn stash_main(window: &mut Window, cx: &mut App) {
    place::keep(window, cx);
    theater::set_open(false, window, cx);
    let main = cx.global_mut::<Main>();
    main.window = None;
    main.tray = true;
    main._shell = None;
    window.remove_window();
}

/// Settings ▸ General ▸ Use system title bar. Never on macOS, where the traffic lights are the
/// frame and there is nothing to choose, as in the Tauri app.
pub(crate) fn system_frame(db: &topify_core::db::Db) -> bool {
    !cfg!(target_os = "macos") && db.get_setting("system_titlebar").as_deref() == Some("true")
}

/// The main window takes the frame Settings now asks for (D118). Linux asks the compositor in
/// place; Windows sets it only when a window is made, so there the window closes and opens again
/// where it was, with Settings back on General. Deferred: the switch that asks is inside the
/// window's own update.
pub(crate) fn reframe_main(cx: &mut App) {
    cx.defer(|cx| {
        let Some(main) = cx.global::<Main>().window else { return };
        let system = system_frame(&nav::state(cx).db);
        let _ = main.update(cx, |_, window, cx| {
            if cfg!(windows) {
                stash_main(window, cx);
            } else {
                window.request_decorations(if system {
                    gpui::WindowDecorations::Server
                } else {
                    gpui::WindowDecorations::Client
                });
                // The bar and Settings read what was granted.
                window.refresh();
            }
        });
        if cfg!(windows) {
            show_main(cx);
            // Untyped, as in `first_shown`: the dialog reads the root a typed update holds.
            if let Some(main) = cx.global::<Main>().window.map(gpui::AnyWindowHandle::from) {
                let _ = main.update(cx, |_, window, cx| open_settings(window, cx));
            }
        }
    });
}

/// Bring the main window back from the tray, the Dock or the mini player, or forward when it is
/// open: the tray, the Dock icon on macOS, a second launch, an MPRIS Raise
/// (`tray::show_main` in the Tauri app).
pub(crate) fn show_main(cx: &mut App) {
    let main = cx.global::<Main>();
    if let Some(window) = main.window {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    if !main.tray {
        return mini::back(cx);
    }
    let models = main.models.clone();
    let opening = main.first.is_some();
    // Taken only once the window is being built, so a window that fails to open leaves it for
    // the next try.
    let init = |window: &mut Window, cx: &mut App| {
        if let Some(first) = cx.global_mut::<Main>().first.take() {
            first(window, cx)
        }
    };
    match main_window(models, init, cx) {
        Ok(window) => {
            let _ = window.update(cx, |_, window, _| window.activate_window());
            cx.activate(true);
            if opening {
                first_shown(window, cx);
            }
        }
        // Still in the tray, which can try again.
        Err(e) => tracing::error!("tray: the main window would not open again: {e:#}"),
    }
}

/// A link handed in from outside (#348), the window's answer to the Tauri app's `open-link`
/// (`LinkDialog.svelte`'s `fromArgs`): show the window, then open what the arguments carry the way
/// the titlebar's field and the palette open a pasted one, the palette asking what to do with a
/// song while there is a queue. Nothing to open, or no link among them, says so as a paste does.
fn open_link_args(args: Vec<String>, cx: &mut App) {
    show_main(cx);
    let Some(window) = cx.global::<Main>().window else { return };
    // Not the typed handle: its `update` holds the kit's `Root`, which opening a dialog needs.
    let window = gpui::AnyWindowHandle::from(window);
    let _ = window.update(cx, |_, window, cx| match palette::launch(&args) {
        palette::Launch::Open(text, link) => palette::hand_in(&text, link, window, cx),
        palette::Launch::Invalid => toast::error(cx, t("dialogs.link.invalid_link")),
        palette::Launch::Nothing => {}
    });
}

/// The main window and its shell. The shell is kept while the mini player stands in for the
/// window, so the shortcuts still play from there, and let go in the tray, where nothing can type
/// into it; the next main window replaces it.
pub(crate) struct Main {
    pub(crate) window: Option<WindowHandle<Root>>,
    models: Models,
    /// ✕ closed the window into the tray, and it is still there.
    tray: bool,
    /// The first window's setup, while the app started in the tray has not opened one yet.
    first: Option<First>,
    _shell: Option<(Entity<Shell>, Subscription)>,
}

impl Global for Main {}

/// A field let go of: focus goes back to the shell, never to nothing. With nothing focused a key
/// reaches only the kit's root, not the shell's key-down, and the lyric editor's F/J tap was lost
/// after Enter in its line field until a click.
pub(super) fn focus_shell(window: &mut Window, cx: &mut App) {
    if let Some(shell) = cx.global::<Ui>().shell.as_ref().and_then(|s| s.upgrade()) {
        let focus = shell.read(cx).focus.clone();
        window.focus(&focus, cx);
    }
}

/// Settings over the main window, from a view that has no way to the shell (the lyrics footer).
pub(super) fn open_settings(window: &mut Window, cx: &mut App) {
    open_settings_at(settings::Tab::General, window, cx)
}

/// Settings on Devices, from the player bar's devices button. Deferred, as above.
pub(super) fn open_devices(cx: &mut App) {
    cx.defer(|cx| {
        if let Some(w) = cx.active_window() {
            let _ =
                w.update(cx, |_, window, cx| open_settings_at(settings::Tab::Devices, window, cx));
        }
    });
}

/// Settings on Data and storage at the automatic backups, from the bell's failing-backup notice.
/// Deferred, as above.
pub(super) fn open_backup_settings(cx: &mut App) {
    cx.defer(|cx| {
        if let Some(w) = cx.active_window() {
            let _ = w.update(cx, |_, window, cx| {
                let land = Some("settings.data.auto_backup".into());
                open_settings_on(settings::Tab::Data, land, window, cx);
            });
        }
    });
}

/// Settings on one of its tabs (the titlebar's Discord and Last.fm menus).
fn open_settings_at(tab: settings::Tab, window: &mut Window, cx: &mut App) {
    open_settings_on(tab, None, window, cx);
}

/// Settings on Playback, scrolled to karaoke and lit (`openKaraokeSettings`).
pub(super) fn open_karaoke_settings(window: &mut Window, cx: &mut App) {
    open_settings_on(settings::Tab::Playback, Some(settings::KARAOKE.into()), window, cx);
}

/// Settings on Scrobbling with `song`'s own edit open: its menu's Edit scrobble (#404).
pub(super) fn open_scrobble_edit(song: innertube::SongItem, window: &mut Window, cx: &mut App) {
    if let Some(s) = open_settings_on(settings::Tab::Scrobbling, None, window, cx) {
        s.update(cx, |s, cx| s.edit_scrobble(song, window, cx));
    }
}

/// Settings on `tab`, scrolled to the row whose title key is `land`, as a search hit lands.
fn open_settings_on(
    tab: settings::Tab,
    land: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<settings::Settings>> {
    let shell = cx.try_global::<Main>().and_then(|m| m._shell.as_ref()).map(|(s, _)| s.clone())?;
    Some(shell.update(cx, |s, cx| s.open_settings(tab, land, window, cx)))
}

/// The engine's state as the window sees it, kept current by the event pump in [`open`].
#[derive(Clone)]
pub struct Models {
    pub playback: Entity<Playback>,
    pub queue: Entity<Queue>,
    pub lyrics: Entity<NowLyrics>,
    pub library: Entity<Library>,
}

/// Hands the cards what plays (`cards::set_now`).
fn mark_now(playback: &Entity<Playback>, queue: &Entity<Queue>, cx: &mut App) {
    let (song, album) = playback
        .read(cx)
        .now
        .as_ref()
        .map_or((None, None), |s| (Some(s.video_id.clone()), s.album_id.clone()));
    let from = sidebar::playing_from(queue.read(cx)).and_then(|(id, _)| id);
    cards::set_now(cards::Now { song, album, from }, cx);
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Tab {
    #[default]
    Queue,
    Lyrics,
    /// The track's comments (comments.rs): a tab of the view only, with no bar button or side
    /// panel (D79).
    Comments,
}

/// The ambient light (`prefs.ambient`): the Tauri app keeps it in the SQLite settings both apps
/// read, so native keeps the same key rather than one of its own (D5).
pub(super) const AMBIENT_KEY: &str = "ambient_light";

/// What the window shows besides the page: the now-playing view, its tab, and the two side panels
/// (the web UI's `np` and `+layout`'s panel state). Tabbed, the app's default
/// (`appearance.tabbedPlayer`): the open view carries queue and lyrics as tabs, so the side panels
/// step aside without closing and the bar's two buttons switch its tabs. Untabbed, the bar's
/// buttons only ever open the side panels, which stay over the open view.
#[derive(Debug)]
pub struct Panels {
    pub player: bool,
    pub tab: Tab,
    /// The tab open before Comments, to go back to when a local file plays (it has none).
    pub before_comments: Tab,
    /// The lyrics enlarged: over the whole view in the player, over the page as a side panel.
    pub big: bool,
    pub queue: bool,
    pub lyrics: bool,
    /// The classic player layout (`appearance.classicPlayer`).
    pub classic: bool,
    /// Queue and lyrics stay side panels while the view is open (`appearance.tabbedPlayer` off).
    pub untabbed: bool,
    /// Theater mode is up (theater.rs), and whether opening it made the window fullscreen.
    pub theater: bool,
    /// The Recap, while it is told (stats/recap.rs).
    pub recap: Option<Entity<stats::recap::Recap>>,
    pub theater_fs: bool,
    /// Theater's two columns, as last switched.
    pub theater_lyrics: bool,
    pub theater_queue: bool,
    /// The stage's album and year line (`appearance.playerAlbum`).
    pub album: bool,
    /// The line being sung under the stage's cover (`appearance.coverLyric`).
    pub cover: bool,
    /// A click on empty space closes the player view, and one on the bar toggles it
    /// (`appearance.emptyClickTogglesPlayer`).
    pub empty_click: bool,
    /// The view glows with the music video's colours (`ambient_light`, in the settings the Tauri
    /// app shares).
    pub ambient: bool,
    /// The theme takes the playing cover's colour (`appearance.artworkAccent`).
    pub artwork: bool,
    /// Starting a song, album or playlist opens the view (`appearance.openPlayerOnPlay`, #64).
    pub open_on_play: bool,
    /// The cover, blurred, lights the view and theater (`appearance.artworkBackground`).
    pub artwork_bg: bool,
    /// A playlist's header shows its cover blurred (`appearance.blurPlaylistHeader`, #461). Not the
    /// player's, but read where the rest are: the page reads it in render.
    pub blur_header: bool,
    /// The way back to a playing row that scrolled away, on a page and in the queue
    /// (`appearance.nowPlayingPill`).
    pub now_pill: bool,
    /// What plays stands at the page's right while nothing else does (side.rs).
    pub side: bool,
    /// The playing cover, blurred, lights the window's ground (backdrop.rs).
    pub backdrop: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Panels {
            player: false,
            tab: Tab::Queue,
            before_comments: Tab::Queue,
            big: false,
            queue: false,
            lyrics: false,
            classic: false,
            untabbed: false,
            theater: false,
            recap: None,
            theater_fs: false,
            theater_lyrics: false,
            theater_queue: false,
            album: true,
            cover: true,
            empty_click: false,
            ambient: false,
            artwork: false,
            open_on_play: false,
            artwork_bg: true,
            blur_header: false,
            now_pill: true,
            side: true,
            backdrop: true,
        }
    }
}

impl Panels {
    /// The player view's switches, as Settings left them.
    fn load(db: &topify_core::db::Db) -> Self {
        Panels {
            classic: db.get_setting(now::CLASSIC_KEY).as_deref() == Some("1"),
            untabbed: db.get_setting(now::TABBED_KEY).as_deref() == Some("0"),
            theater_lyrics: db.get_setting(theater::LYRICS_KEY).as_deref() != Some("0"),
            theater_queue: db.get_setting(theater::QUEUE_KEY).as_deref() == Some("1"),
            album: db.get_setting(now::ALBUM_KEY).as_deref() != Some("0"),
            cover: db.get_setting(now::COVER_KEY).as_deref() != Some("0"),
            // Off as they come: a click on the bar does what its button says, and music starts
            // where you are, with the plate at the right saying what plays.
            empty_click: db.get_setting(now::EMPTY_CLICK_KEY).as_deref() == Some("1"),
            // The Tauri app's own key: "true" or "false" (Settings ▸ Playback ▸ Ambient light).
            ambient: db.get_setting(AMBIENT_KEY).as_deref() == Some("true"),
            artwork: db.get_setting(crate::theme::ARTWORK_KEY).as_deref() == Some("1"),
            open_on_play: db.get_setting(now::OPEN_ON_PLAY_KEY).as_deref() == Some("1"),
            artwork_bg: db.get_setting(now::ARTWORK_BG_KEY).as_deref() != Some("0"),
            blur_header: db.get_setting(detail::BLUR_HEADER_KEY).as_deref() == Some("1"),
            now_pill: db.get_setting(detail::NOW_PILL_KEY).as_deref() != Some("0"),
            side: db.get_setting(side::KEY).as_deref() != Some("0"),
            backdrop: db.get_setting(backdrop::KEY).as_deref() == Some("1"),
            ..Default::default()
        }
    }
    /// The open view carries the queue and lyrics as its tabs.
    fn tabs(&self) -> bool {
        self.player && !self.untabbed
    }
    pub fn show_queue(&self) -> bool {
        self.queue && !self.tabs()
    }
    pub fn show_lyrics(&self) -> bool {
        self.lyrics && !self.tabs()
    }
    /// The queue list is on screen: the view's queue tab (tabbed), the side panel (untabbed), or
    /// theater's queue column. Theater always covers the side panels, so it stands alone.
    pub fn queue_open(&self) -> bool {
        if self.theater {
            self.theater_queue
        } else {
            self.queue_lit()
        }
    }
    /// The bar's queue button reads as pressed.
    pub fn queue_lit(&self) -> bool {
        if self.tabs() {
            self.tab == Tab::Queue
        } else {
            self.queue
        }
    }
    pub fn lyrics_lit(&self) -> bool {
        if self.tabs() {
            self.tab == Tab::Lyrics
        } else {
            self.lyrics
        }
    }
    pub fn toggle_queue(&mut self) {
        if self.tabs() {
            self.set_tab(Tab::Queue)
        } else {
            self.queue = !self.queue;
            // One plate for both; enlarged, the lyrics have the page's instead.
            self.lyrics &= !self.queue || self.big;
        }
    }
    pub fn toggle_lyrics(&mut self) {
        if self.tabs() {
            self.set_tab(Tab::Lyrics)
        } else {
            self.lyrics = !self.lyrics;
            // On the page's plate, but beside an open player view.
            self.big = self.lyrics && !self.player;
            self.queue &= !self.lyrics || self.big;
        }
    }
    /// The lyrics on the page's plate, from wherever a line of them shows.
    pub fn open_words(&mut self) {
        self.player = false;
        self.lyrics = true;
        self.big = true;
    }
    /// From the page's plate to the one at its right, and back.
    pub fn resize_lyrics(&mut self) {
        self.big = !self.big;
        self.queue &= self.big;
    }
    /// The bar's button and the cover: what plays, at the page's right. Under the queue or the
    /// lyrics it comes back up; showing, it goes.
    pub fn toggle_side(&mut self) {
        let over = self.show_queue() || (self.show_lyrics() && !self.big);
        if over || self.player {
            self.queue = false;
            self.lyrics &= self.big && !self.player;
            self.set_view(false);
            self.side = true;
        } else {
            self.side = !self.side;
        }
    }
    /// The player view opened or shut, the lyrics left as they are.
    fn set_view(&mut self, open: bool) {
        self.player = open;
    }
    pub fn set_tab(&mut self, tab: Tab) {
        if tab == Tab::Comments && self.tab != Tab::Comments {
            self.before_comments = self.tab;
        }
        self.tab = tab;
        // Nothing to enlarge on the queue tab.
        self.big &= tab == Tab::Lyrics;
    }
    pub fn set_player(&mut self, open: bool) {
        // The page's lyrics are not left behind the view, to be there when it shuts.
        self.lyrics &= !self.big || self.player;
        self.player = open;
        self.big = false;
    }
    /// The line under the cover: the enlarged lyrics tab, which Esc steps back out of; untabbed,
    /// the lyrics panel.
    pub fn open_lyrics(&mut self) {
        if self.untabbed {
            self.lyrics = true;
            return;
        }
        self.set_tab(Tab::Lyrics);
        self.big = true;
    }
    /// Esc: out of the enlarged lyrics, then out of the view. Whether it did anything.
    pub fn back(&mut self) -> bool {
        if self.big && !self.player {
            self.big = false;
            self.lyrics = false;
        } else if self.big {
            self.big = false;
        } else if self.player {
            self.player = false;
        } else {
            return false;
        }
        true
    }
    /// Something on screen reads the playing song's lyrics: only then are they fetched.
    pub fn wants_lyrics(&self) -> bool {
        // The open view reads them in its lyrics tab, or in the line under the stage's cover.
        let view = self.player && (self.tab == Tab::Lyrics || self.cover && !self.classic);
        view || self.show_lyrics()
            || (self.side && !self.player)
            || (self.theater && self.theater_lyrics)
    }
}

pub struct Shell {
    /// Keeps the window's place once it stops moving ([`place::keep`]).
    moved: gpui::Task<()>,
    state: Arc<AppState>,
    models: Models,
    nav: Entity<Nav>,
    panels: Entity<Panels>,
    home: Entity<HomePage>,
    search: Entity<SearchPage>,
    /// The titlebar's search field and its typeahead.
    top_search: Entity<topbar::TopSearch>,
    library: Entity<LibraryPage>,
    history: Entity<HistoryPage>,
    stats: Entity<StatsPage>,
    /// The album, artist or playlist page on screen, or the last one shown.
    detail: Option<Entity<DetailPage>>,
    /// The browse grid on screen, or the last one shown.
    grid: Option<Entity<GridPage>>,
    /// The folder page on screen, or the last one shown.
    folder: Option<Entity<folders::FolderPage>>,
    /// While its page shows.
    settings: Option<Entity<settings::Settings>>,
    /// The lyric editor while it is the page; dropped (its draft saved) when it is left.
    editor: Option<Entity<editor::Editor>>,
    /// The editor's word-track playhead, drawn above the page (D23).
    playhead: Entity<editor::Playhead>,
    edit_spot: std::rc::Rc<std::cell::Cell<Option<editor::Spot>>>,
    queue_list: Entity<QueueList>,
    lyrics_view: Entity<LyricsView>,
    now: Entity<NowPlaying>,
    /// The now-playing view's tabs and its lit room, siblings of `now` (now.rs says why).
    np_column: Entity<now::NpColumn>,
    room: Entity<room::Room>,
    backdrop: Entity<backdrop::Backdrop>,
    now_side: Entity<side::NowSide>,
    /// The play or pause flashed over the stage's cover, drawn above the view.
    flash: Entity<now::Flash>,
    /// The music video's picture, drawn above the view at the stage's box, or over the window.
    picture: Entity<video::Picture>,
    videos: Entity<video::Videos>,
    bar: Entity<PlayerBar>,
    /// The update banner over the window's foot (updates.rs).
    update_banner: Entity<updates::Banner>,
    recap_offer: Entity<stats::recap::offer::Offer>,
    zoom_bubble: Entity<zoom::Bubble>,
    /// Middle-click autoscroll and its mark (autoscroll.rs).
    autoscroll: Entity<autoscroll::AutoScroll>,
    sidebar: Entity<sidebar::Sidebar>,
    /// Theater mode's views and its own room (theater.rs).
    theater: Entity<theater::Stage>,
    chrome: Entity<theater::Chrome>,
    calm: Entity<theater::Calm>,
    theater_room: Entity<room::Room>,
    focus: FocusHandle,
    /// The song the bar and the view are showing, so a position tick does not re-render this.
    showing: Option<String>,
    /// In a Listen Together room: the titlebar's button reads so.
    in_room: bool,
    /// The account the pages were made for (`account::Account::epoch`).
    epoch: u32,
    /// The page the scrollbar is over, its list, and how far down that was when last seen.
    scrolled: Option<(gpui::EntityId, gpui::ListState, gpui::Pixels)>,
    /// The song whose cover the theme's colours were last read from, while they follow it.
    art_for: Option<(String, Option<String>)>,
    /// Held, not detached: a rebuild replaces this Shell in place and drops the old ones.
    _subs: Vec<Subscription>,
}

/// Files dropped anywhere in the window: a Topify backup opens its restore, another scrobbler's
/// export Settings on it; the Spotify export, one of its files or a CSV opens the import
/// (`handleImportDrop`). A view that takes files of its own passes on the rest: GPUI ends the drag at
/// the first view that listens, even one that refuses it.
fn files_dropped(paths: &gpui::ExternalPaths, window: &mut Window, cx: &mut App) {
    if !backup::dropped(paths, window, cx) {
        settings::scrobble_dropped(paths, window, cx, import::dropped)
    }
}

impl Shell {
    /// Search picked in the sidebar: its field takes the cursor.
    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Once a move to the search page has been told: arriving there takes the focus off the field.
        cx.defer_in(window, |this, window, cx| {
            if !this.top_search.update(cx, |s, cx| s.take(window, cx)) {
                this.search.update(cx, |s, cx| s.focus_field(window, cx));
            }
        });
    }

    /// Every view of the window, over the models that outlive them.
    fn new(models: Models, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let ui = cx.global::<Ui>();
        let (state, nav, panels) = (ui.state.clone(), ui.nav.clone(), ui.panels.clone());
        let home = cx.new(|cx| {
            HomePage::new(state.clone(), models.playback.clone(), models.queue.clone(), cx)
        });
        let search = cx.new(|cx| SearchPage::new(state.clone(), window, cx));
        let library =
            cx.new(|cx| LibraryPage::new(state.clone(), models.library.clone(), window, cx));
        let history = cx.new(|cx| HistoryPage::new(state.clone(), window, cx));
        let stats = cx.new(|cx| StatsPage::new(state.clone(), cx));
        let edit_spot = std::rc::Rc::new(std::cell::Cell::new(None));
        let playhead = {
            let (pb, spot) = (models.playback.clone(), edit_spot.clone());
            cx.new(|cx| editor::Playhead::new(pb, spot, cx))
        };
        let queue_list =
            cx.new(|cx| QueueList::new(state.clone(), models.queue.clone(), panels.clone(), cx));
        let lyrics_view =
            cx.new(|cx| LyricsView::new(state.clone(), &models, panels.clone(), window, cx));
        let cover_lyric = cx.new(|cx| CoverLyric::new(&models, panels.clone(), cx));
        let flash = cx.new(|_| now::Flash::new());
        let glow = room::Glow::default();
        let vh = cx.global::<video::Handle>();
        let (videos, picture, video_glow) =
            (vh.videos.clone(), vh.picture.clone(), vh.glow.clone());
        let now = cx.new(|cx| {
            NowPlaying::new(
                state.clone(),
                &models,
                panels.clone(),
                cover_lyric,
                flash.clone(),
                glow.clone(),
                videos.clone(),
                picture.clone(),
                cx,
            )
        });
        let comments_view = cx.new(|cx| {
            comments::CommentsView::new(
                state.clone(),
                models.playback.clone(),
                models.queue.clone(),
                window,
                cx,
            )
        });
        let np_column = cx.new(|cx| {
            now::NpColumn::new(
                panels.clone(),
                models.playback.clone(),
                queue_list.clone(),
                lyrics_view.clone(),
                comments_view,
                cx,
            )
        });
        let (pb, stage) = (models.playback.clone(), now.entity_id());
        let room = cx.new(|cx| {
            let vg = video_glow.clone();
            room::Room::new(pb, panels.clone(), stage, false, glow, videos.clone(), vg, cx)
        });
        picture.update(cx, |p, _| p.room = room.downgrade());
        let backdrop =
            cx.new(|cx| backdrop::Backdrop::new(models.playback.clone(), panels.clone(), cx));
        let now_side = cx.new(|cx| side::NowSide::new(state.clone(), &models, panels.clone(), cx));
        let bar = cx.new(|cx| PlayerBar::new(state.clone(), &models, panels.clone(), window, cx));
        let update_banner = cx.new(updates::Banner::new);
        let recap_offer = cx.new(|cx| stats::recap::offer::Offer::new(state.clone(), cx));
        let zoom_bubble = cx.new(zoom::Bubble::new);
        let autoscroll = cx.new(|_| autoscroll::AutoScroll::default());
        let calm = cx.new(|cx| theater::Calm::new(&models.playback, &panels, window, cx));
        let theater_glow = room::Glow::default();
        let theater = cx.new(|cx| {
            let (lv, ql) = (lyrics_view.clone(), queue_list.clone());
            let (p, c, f, g) = (panels.clone(), calm.clone(), flash.clone(), theater_glow.clone());
            theater::Stage::new(state.clone(), &models, p, c, f, g, lv, ql, cx)
        });
        let chrome = cx.new(|cx| {
            theater::Chrome::new(
                state.clone(),
                &models,
                panels.clone(),
                calm.clone(),
                bar.clone(),
                cx,
            )
        });
        let theater_room = cx.new(|cx| {
            let (pb, stage) = (models.playback.clone(), theater.entity_id());
            room::Room::new(
                pb,
                panels.clone(),
                stage,
                true,
                theater_glow,
                videos.clone(),
                video_glow,
                cx,
            )
        });
        let me = cx.entity().downgrade();
        let sidebar = cx.new(|cx| sidebar::Sidebar::new(models.clone(), me, cx));
        // The page's scrollbar is this view's, so a drag redraws this one: the page is cached and
        // draws again only when told.
        let dragged = cx.observe_self(|this, cx| {
            let Some((page, list, seen)) = &mut this.scrolled else { return };
            let at = list.scroll_px_offset_for_scrollbar().y;
            if std::mem::replace(seen, at) != at {
                gpui::App::notify(cx, *page);
            }
        });
        let mut subs = vec![dragged];
        // What had the focus is gone (a menu's page, a row of buttons scrolled away): what held it has
        // it now, else the shell, or the shell's keys would die until a click.
        subs.push(cx.on_focus_lost(window, |this, window, cx| {
            let to = window.focus_lost_restore_target(cx).unwrap_or_else(|| this.focus.clone());
            window.focus(&to, cx);
        }));
        let mut side = panels.read(cx).side;
        subs.push(cx.observe_in(&panels, window, move |this, panels, window, cx| {
            let now = panels.read(cx).side;
            if now != side {
                side = now;
                this.state.db.set_setting(side::KEY, if now { "1" } else { "0" });
            }
            // The player view comes over a list that has the keyboard, or goes: its keys go back.
            if let Some(d) = this.detail.as_ref().map(|d| d.read(cx)) {
                if d.rows_focused(window) && (d.covered || panels.read(cx).player) {
                    window.focus(&this.focus, cx);
                }
            }
            covers::moved(window, cx);
            this.want_lyrics(cx);
            cx.notify();
        }));
        // Moved to another screen: the zoom it draws at is the largest that screen fits, up to the
        // one chosen (nothing while that stays the same).
        subs.push(cx.observe_window_bounds(window, |this, window, cx| {
            zoom::follow_screen(window, cx);
            // Once it rests: a drag reports every step.
            this.moved = cx.spawn_in(window, async move |_, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                let _ = cx.update(|window, cx| place::keep(window, cx));
            });
        }));
        // Going anywhere closes theater: a fullscreen view over the page would only hide it.
        subs.push(cx.observe_in(&nav, window, |this, _, window, cx| {
            if this.panels.read(cx).theater {
                theater::set_open(false, window, cx);
            }
            covers::moved(window, cx);
            this.show_page(window, cx)
        }));
        subs.push(cx.observe(&videos, |_, _, cx| cx.notify()));
        // The titlebar's field runs on the search page.
        let top_search = cx.new(|cx| topbar::TopSearch::new(window, cx));
        let to_search = search.clone();
        subs.push(cx.subscribe_in(
            &top_search,
            window,
            move |this, _, ev: &topbar::Search, window, cx| {
                if ev.0.is_empty() {
                    to_search.update(cx, |s, cx| s.clear(cx));
                    return;
                }
                to_search.update(cx, |s, cx| s.run(ev.0.clone(), window, cx));
                nav::go(Page::Search, cx);
                // The results are what comes next: Space plays again, and nothing hangs open.
                this.focus.focus(window, cx);
            },
        ));
        // And shows what the page landed on: Back, a recent search, a mood.
        // The page tells of more than its search (what plays, for one), also while another is open:
        // only another search takes the place of what is typed.
        let top = top_search.clone();
        let mut shown = String::new();
        subs.push(cx.observe_in(&search, window, move |this, search, window, cx| {
            let page = this.nav.read(cx).page.clone();
            let query = topbar::shown_query(&page, search.read(cx).query()).to_owned();
            if shown != query {
                shown.clone_from(&query);
                top.update(cx, |t, cx| t.follow(&query, window, cx));
            }
        }));
        // Away from the search page it stands empty for the next one.
        let (top, on_page) = (top_search.clone(), search.clone());
        // The keys are heard from what has the focus up: with nothing holding it (a dialog closed),
        // Escape and F would reach no one.
        subs.push(cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)));
        let mut last = (nav.read(cx).page.clone(), nav.read(cx).search().cloned());
        subs.push(cx.observe_in(&nav, window, move |this, nav, window, cx| {
            // Another page or search is what comes next, and the field lets the keyboard go: it
            // would open its panel again whenever a menu or a dialog handed it back. Its X leaves
            // an empty search page, where the next words are typed.
            let page = nav.read(cx).page.clone();
            let entry = (page.clone(), nav.read(cx).search().cloned());
            let emptied = entry.1.is_none() && top.read(cx).is_empty(cx);
            if std::mem::replace(&mut last, entry.clone()) != entry
                && !emptied
                && top.read(cx).focused(window, cx)
            {
                this.focus.focus(window, cx);
            }
            let query = topbar::shown_query(&page, on_page.read(cx).query()).to_owned();
            top.update(cx, |t, cx| t.follow(&query, window, cx));
        }));
        // "System" follows the desktop when it switches between light and dark.
        subs.push(cx.observe_window_appearance(window, |this, _, cx| {
            let db = &this.state.db;
            if db.get_setting(crate::theme::MODE_KEY).as_deref() == Some("system") {
                crate::theme::apply_saved(&db, cx);
            }
        }));
        subs.push(cx.observe(&models.library, |_, _, cx| cx.notify()));
        // What the titlebar holds, and what of it is on.
        subs.extend(topbar::watch(&models, cx));
        // What plays, for every card's mark: a new song, or a play from another playlist.
        mark_now(&models.playback, &models.queue, cx);
        let q = models.queue.clone();
        subs.push(cx.observe(&models.playback, move |_, pb, cx| mark_now(&pb, &q, cx)));
        let pb = models.playback.clone();
        subs.push(cx.observe(&models.queue, move |_, q, cx| mark_now(&pb, &q, cx)));
        subs.push(cx.observe(&models.playback, |this, pb, cx| {
            let id = pb.read(cx).now.as_ref().map(|s| s.video_id.clone());
            if id != this.showing {
                this.showing = id;
                this.want_lyrics(cx);
                cx.notify();
            }
        }));
        let focus = cx.focus_handle();
        let showing = models.playback.read(cx).now.as_ref().map(|s| s.video_id.clone());
        let lt = together::model(cx);
        let in_room = lt.read(cx).in_room();
        subs.push(cx.observe(&lt, |this: &mut Shell, lt, cx| {
            let on = lt.read(cx).in_room();
            if on != this.in_room {
                this.in_room = on;
                cx.notify();
            }
        }));
        let account = account::entity(cx);
        let epoch = account.read(cx).epoch;
        subs.push(cx.observe_in(&account, window, |this, account, window, cx| {
            let epoch = account.read(cx).epoch;
            if epoch != this.epoch {
                this.epoch = epoch;
                // Afterwards: making the views again drops the subscription running this.
                cx.defer_in(window, |this, window, cx| this.rebuild(window, cx));
            }
            cx.notify();
        }));
        let mut shell = Shell {
            moved: gpui::Task::ready(()),
            state,
            models,
            nav,
            panels,
            home,
            search,
            top_search,
            library,
            detail: None,
            history,
            stats,
            grid: None,
            folder: None,
            settings: None,
            editor: None,
            playhead,
            edit_spot,
            queue_list,
            lyrics_view,
            now,
            np_column,
            room,
            backdrop,
            now_side,
            flash,
            picture,
            videos,
            bar,
            update_banner,
            recap_offer,
            zoom_bubble,
            autoscroll,
            sidebar,
            theater,
            chrome,
            calm,
            theater_room,
            focus,
            showing,
            in_room,
            epoch,
            scrolled: None,
            art_for: None,
            _subs: subs,
        };
        shell.show_page(window, cx);
        // The song of the last run is there already: no change will ask for its lyrics.
        shell.want_lyrics(cx);
        shell
    }

    /// "Adapt colors to artwork" (`applyArtworkAccent`): the theme takes the playing cover's colour,
    /// read off the bar's 120 px cover, so it costs no request and lands with the cover. Called in
    /// render: a cover still loading redraws this view when it lands. The colours change in one
    /// step: a fade would bake the lit room, Home's light and every page backdrop again each frame.
    fn follow_art(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = self.panels.read(cx).artwork;
        let song = on.then(|| self.models.playback.read(cx).now.clone()).flatten();
        let key = song.as_ref().map(|s| (s.video_id.clone(), s.thumbnail.clone()));
        if key == self.art_for {
            return;
        }
        // A cover with no colour (or none at all) gives the theme its own back (#522).
        let rgb = match &song {
            Some(s) => match motion::resolve(&cover_src(s, 120), window, cx) {
                Some(art) => art.and_then(|a| room::cover_colour(&a)),
                None => return,
            },
            None => None,
        };
        self.art_for = key;
        if crate::theme::set_art(rgb) {
            // Not inside this draw: the theme repaints every view.
            let state = self.state.clone();
            cx.defer(move |cx| crate::theme::apply_saved(&state.db, cx));
        }
    }

    /// Escape on a page in select mode leaves it. Whether it did.
    fn stop_selecting(&mut self, cx: &mut Context<Self>) -> bool {
        fn leave<P: select::Picking>(page: &Entity<P>, cx: &mut App) -> bool {
            page.update(cx, |p, cx| {
                let up = p.bar_up();
                if up {
                    p.set_selecting(false, cx);
                }
                up
            })
        }
        match (&self.nav.read(cx).page, &self.detail) {
            (Page::Search, _) => leave(&self.search, cx),
            (Page::Album(_) | Page::Playlist(_), Some(d)) => leave(d, cx),
            _ => false,
        }
    }

    /// Tab while nothing is focused, on a page whose rows take the keyboard: to them (D210). The page's
    /// own buttons are a Shift+Tab away. Not under a view or a dialog that covers the page.
    fn tab_to_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let p = self.panels.read(cx);
        let covered =
            p.player || p.theater || gpui_component::WindowExt::has_active_dialog(window, cx);
        if covered || window.focused(cx).is_some_and(|f| f != self.focus) {
            return false;
        }
        match (&self.nav.read(cx).page, &self.detail) {
            (Page::Playlist(_), Some(d)) => d.update(cx, |d, cx| d.focus_rows(window, cx)),
            _ => false,
        }
    }

    /// The page `nav` points at: an album, artist or playlist page is made for it (and fetched).
    fn show_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layer = cx.global::<Ui>().hover.clone();
        layer.update(cx, |l, cx| {
            l.clear();
            cx.notify();
        });
        // Home draws its header canvas again when it shows.
        hover::BACKDROP.take();
        hover::uncover();
        let page = self.nav.read(cx).page.clone();
        if page != Page::Settings {
            self.settings = None;
        }
        // Left: the draft goes to disk and the player gets its tempo back.
        if self
            .editor
            .as_ref()
            .is_some_and(|e| page != Page::Editor(e.read(cx).video_id().to_string()))
        {
            if let Some(e) = self.editor.take() {
                e.update(cx, |e, cx| e.leave(cx));
            }
        }
        match &page {
            Page::Editor(id) => {
                if self.editor.is_none() {
                    let st = self.state.clone();
                    match editor::song_for(id, &st, self.models.playback.read(cx)) {
                        Some(song) => {
                            let (spot, panels) = (self.edit_spot.clone(), self.panels.clone());
                            let models = Models {
                                playback: self.models.playback.clone(),
                                queue: self.models.queue.clone(),
                                lyrics: self.models.lyrics.clone(),
                                library: self.models.library.clone(),
                            };
                            self.editor = Some(cx.new(|cx| {
                                editor::Editor::new(st, &models, panels, song, spot, window, cx)
                            }));
                        }
                        // Nothing to edit (a draft deleted meanwhile): back where it came from.
                        None => {
                            cx.defer(|cx| {
                                nav::back(cx);
                            });
                        }
                    }
                }
            }
            Page::Settings => {
                self.settings_view(window, cx);
            }
            Page::Album(_) | Page::Artist(_) | Page::Playlist(_) => {
                if self.detail.as_ref().is_none_or(|d| *d.read(cx).page() != page) {
                    let (state, pb) = (self.state.clone(), self.models.playback.clone());
                    let queue = self.models.queue.clone();
                    self.detail = Some(cx.new(|cx| DetailPage::new(state, page, &pb, &queue, cx)));
                }
            }
            Page::Grid { .. } => {
                if self.grid.as_ref().is_none_or(|g| *g.read(cx).page() != page) {
                    let state = self.state.clone();
                    self.grid = Some(cx.new(|cx| GridPage::new(state, page, window, cx)));
                }
            }
            Page::Folder(id) => {
                if self.folder.as_ref().is_none_or(|f| f.read(cx).id() != id) {
                    let id = id.clone();
                    self.folder = Some(cx.new(|cx| folders::FolderPage::new(id, window, cx)));
                }
            }
            Page::Library => self.library.update(cx, |l, cx| l.refresh(cx)),
            Page::History => self.history.update(cx, |h, cx| h.refresh(cx)),
            Page::Stats => self.stats.update(cx, |s, cx| s.refresh(cx)),
            Page::Search => {
                // Back and the sidebar land on the search this entry holds (`afterNavigate`).
                let route = self.nav.read(cx).search().cloned();
                self.search.update(cx, |s, cx| s.restore(route, window, cx));
            }
            Page::Home => self.home.update(cx, |h, cx| h.shown(cx)),
        }
        cx.notify();
    }

    /// The settings, made as their page opens.
    fn settings_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<settings::Settings> {
        if let Some(view) = &self.settings {
            return view.clone();
        }
        let (shell, win) = (cx.entity().downgrade(), window.window_handle());
        let redraw = move |cx: &mut App| {
            let shell = shell.clone();
            // After the click that made the change: the window is busy until it returns.
            cx.defer(move |cx| {
                let _ = win.update(cx, |_, window, cx| {
                    let _ = shell.update(cx, |this, cx| this.rebuild(window, cx));
                });
            });
        };
        let state = self.state.clone();
        let view =
            cx.new(|cx| settings::Settings::new(state, std::rc::Rc::new(redraw), window, cx));
        self.settings = Some(view.clone());
        view
    }

    /// Settings at `tab`, or at the row whose title key is `land`.
    fn open_settings(
        &mut self,
        tab: settings::Tab,
        land: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<settings::Settings> {
        use gpui_component::WindowExt as _;
        let view = self.settings_view(window, cx);
        view.update(cx, |s, cx| s.show(tab, land, window, cx));
        window.close_all_dialogs(cx);
        if self.panels.read(cx).theater {
            theater::set_open(false, window, cx);
        }
        let focus = view.read(cx).focus.clone();
        nav::go(Page::Settings, cx);
        focus.focus(window, cx);
        view
    }

    /// Make every view again, for a new language: strings stored when a view was made (input
    /// placeholders) and pages YouTube answered in the old one. A theme needs none of this: the
    /// kit's theme update repaints every view, cached ones included. The page, the panels and what
    /// plays stay, and so does an open dialog (the kit's root holds it; this Shell is replaced in
    /// place).
    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (focus, settings) = (self.focus.clone(), self.settings.take());
        *self = Shell::new(self.models.clone(), window, cx);
        (self.focus, self.settings) = (focus, settings);
        // The library's cards outlive the Shell: read again, they come back in the new words,
        // YouTube's and ours (On Repeat, this machine's playlists).
        let (library, st) = (cx.global::<nav::Ui>().library.clone(), self.state.clone());
        library.update(cx, |l, cx| {
            if l.loaded {
                l.load(&st, cx);
            }
        });
        cx.notify();
    }

    /// Fetch the playing song's lyrics once something on screen shows them.
    fn want_lyrics(&mut self, cx: &mut Context<Self>) {
        if !self.panels.read(cx).wants_lyrics() {
            return;
        }
        let Some(song) = self.models.playback.read(cx).now.clone() else { return };
        let state = self.state.clone();
        self.models.lyrics.update(cx, |l, cx| l.want(&state, &song, cx));
    }

    /// Where the music video shows this frame, and whether anyone can see it (`np`: how far the
    /// now-playing view is open; theater always shows it). Whether it fills the screen (theater's
    /// cinema), returned. Nothing shows it: mpv stops decoding, and the picture fades in again
    /// when it is back.
    fn video(
        &mut self,
        np: f32,
        theater: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let v = self.videos.read(cx);
        let on_stage = v.on_stage(self.models.playback.read(cx).now.as_ref());
        let (asked, frames) = (v.cinema, v.frames.clone());
        // The video went (Song picked, a song without one): cinema goes with it.
        if asked && !on_stage {
            self.videos.update(cx, |v, cx| {
                v.cinema = false;
                cx.notify();
            });
        }
        let cinema = asked && on_stage && theater;
        let staged = on_stage
            && !cinema
            && (theater || (np > 0. && now::parts(self.panels.read(cx), window).0));
        // The room only shows past the view's fly.
        frames.set_glow(staged && (theater || np >= 1.));
        // The room on screen bakes its light from the video's frames.
        let room = if theater { &self.theater_room } else { &self.room };
        let room = room.downgrade();
        self.picture.update(cx, |p, _| p.room = room);
        let pic = self.picture.read(cx);
        if !staged {
            pic.stage_at.set(None);
        }
        if !cinema {
            pic.full_at.set(None);
        }
        if !staged && !cinema {
            self.picture.update(cx, |p, _| p.hide());
        }
        cinema
    }

    /// The window's root: its focus, keys and the mouse's back and forward buttons.
    fn root(&self, bg: gpui::Hsla, fg: gpui::Hsla, cx: &mut Context<Self>) -> gpui::Div {
        // The kit's root under this one paints the page's colour already, over the whole window.
        let own = gpui::Background::from(bg) != cx.theme().tokens.background.into();
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .when(own, |d| d.bg(bg))
            .text_color(fg)
            .track_focus(&self.focus)
            .on_drop(files_dropped)
            // The editor's F/J, armed by the interceptor: tapped here, where `is_held` is known.
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if let Some(e) = this.editor.clone() {
                    let key = &ev.keystroke.key;
                    if e.update(cx, |e, cx| e.tap_armed(key, ev.is_held, cx)) {
                        cx.stop_propagation();
                    }
                }
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let key = ev.keystroke.key.as_str();
                let alt = ev.keystroke.modifiers.alt;
                let v = this.videos.read(cx);
                let (cinema, playing) = (v.cinema, this.models.playback.read(cx).now.clone());
                let on_stage = v.on_stage(playing.as_ref());
                let leaving = key == "escape"
                    && this
                        .detail
                        .as_ref()
                        .is_some_and(|d| d.update(cx, |d, _| std::mem::take(&mut d.leaving)));
                let p = this.panels.read(cx);
                let theater = p.theater;
                let staged = on_stage && (theater || (p.player && now::parts(p, window).0));
                let plain = !ev.keystroke.modifiers.modified() && !ev.is_held;
                if theater {
                    this.calm.update(cx, |c, cx| c.wake(cx));
                }
                // F: fullscreen video, while the video is on the stage (`(F)` in its tooltips):
                // theater's cinema, which the player view opens theater into.
                if key == "f" && plain && staged {
                    video::set_cinema(!(cinema && theater), &this.videos, window, cx);
                    cx.stop_propagation();
                } else if key == "escape" && theater {
                    theater::set_open(false, window, cx);
                    cx.stop_propagation();
                } else if key == "escape" {
                    let stepped = this.panels.update(cx, |p, cx| {
                        let stepped = p.back();
                        if stepped {
                            cx.notify();
                        }
                        stepped
                    });
                    if stepped || this.stop_selecting(cx) {
                        cx.stop_propagation();
                    } else if leaving {
                        // Nothing left to close: the keyboard lets go of the list.
                        window.focus(&this.focus, cx);
                        cx.stop_propagation();
                    }
                } else if (key == "left" && alt && nav::back(cx))
                    || (key == "right" && alt && nav::forward(cx))
                {
                    cx.stop_propagation();
                }
            }))
            // The mouse's back and forward buttons, as in a browser.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|_, _: &MouseDownEvent, _, cx| {
                    nav::back(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|_, _: &MouseDownEvent, _, cx| {
                    nav::forward(cx);
                }),
            )
    }

    /// A plate's head over `body`: the name, then its buttons.
    fn side_panel(
        title: String,
        body: AnyView,
        cached: bool,
        tools: gpui::AnyElement,
        cx: &App,
    ) -> gpui::Div {
        let fill = StyleRefinement::default().flex_1().min_h_0().flex().flex_col();
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex_none()
                    .h(px(52.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_4()
                    .pr_2()
                    .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).child(title))
                    .child(tools),
            )
            .map(|d| match cached {
                true => d.child(body.cached(fill)),
                false => d.child(div().flex_1().min_h_0().flex().flex_col().child(body)),
            })
    }

    /// A plate's cross.
    fn side_close(&self, id: &'static str, shut: fn(&mut Panels), cx: &App) -> gpui::AnyElement {
        let panels = self.panels.clone();
        let muted = cx.theme().muted_foreground;
        icon_button(id, "Cancel01Icon", 16., t("common.close"), muted, cx, move |_, _, cx| {
            panels.update(cx, |p, cx| {
                shut(p);
                cx.notify();
            })
        })
        .into_any_element()
    }

    /// Between the page's plate and the one at its right.
    fn lyrics_size(&self, big: bool, cx: &App) -> gpui::AnyElement {
        let panels = self.panels.clone();
        icon_button(
            "lyrics-size",
            if big { "Minimize01Icon" } else { "Maximize01Icon" },
            16.,
            t(if big { "a11y.shrink_lyrics" } else { "a11y.expand_lyrics" }),
            cx.theme().muted_foreground,
            cx,
            move |_, _, cx| {
                panels.update(cx, |p, cx| {
                    p.resize_lyrics();
                    cx.notify();
                })
            },
        )
        .into_any_element()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::probe::begin();
        self.follow_art(window, cx);
        let theme = cx.theme();
        let (bg, fg) = (theme.background, theme.foreground);
        let frame = backdrop::ground(cx);
        let fill = || StyleRefinement::default().flex_1().min_w_0().min_h_0().flex().flex_col();
        let playing = self.showing.is_some();
        let p = self.panels.read(cx);
        let (player, show_lyrics, big) = (p.player && playing, p.show_lyrics(), p.big);
        // Theater covers everything, the titlebar and the bar included: fullscreen means
        // fullscreen. With nothing playing there is nothing to show, and it closes.
        let theater = p.theater;
        if theater && !playing {
            cx.defer_in(window, |_, window, cx| theater::set_open(false, window, cx));
        }
        if theater && playing {
            let cinema = self.video(0., true, window, cx);
            let calm = self.calm.clone();
            let leaving = calm.clone();
            let pressed = calm.clone();
            return self
                .root(bg, fg, cx)
                .on_mouse_move(move |ev: &gpui::MouseMoveEvent, _, cx| {
                    calm.update(cx, |c, cx| c.moved(ev.position, cx))
                })
                // A pointer that left the window is gone from the stage, and takes its hide with it.
                .on_mouse_exit(move |_: &gpui::MouseExitEvent, _, cx| {
                    leaving.update(cx, |c, cx| c.wake(cx))
                })
                // A click anywhere in theater is input too, whatever it lands on.
                .on_mouse_down(gpui::MouseButton::Left, move |_: &gpui::MouseDownEvent, _, cx| {
                    pressed.update(cx, |c, cx| c.wake(cx))
                })
                .child(crate::probe::mark())
                .child(
                    div()
                        .relative()
                        .size_full()
                        .when(!cinema, |d| {
                            d.child(
                                div().absolute().inset_0().child(
                                    AnyView::from(self.theater_room.clone())
                                        .cached(StyleRefinement::default().size_full()),
                                ),
                            )
                        })
                        .child(
                            div().absolute().inset_0().child(
                                AnyView::from(self.theater.clone())
                                    .cached(StyleRefinement::default().size_full()),
                            ),
                        )
                        .child(div().absolute().size_0().child(AnyView::from(self.picture.clone())))
                        .child(div().absolute().size_0().child(AnyView::from(self.flash.clone())))
                        .child(
                            div().absolute().inset_0().child(AnyView::from(self.chrome.clone())),
                        ),
                )
                .child(AnyView::from(self.zoom_bubble.clone()))
                .child(zoom::gestures())
                .child(motion::smooth_wheel())
                .child(AnyView::from(self.autoscroll.clone()))
                .child(crate::probe::end());
        }
        let page = self.nav.read(cx).page.clone();
        let still = motion::still(cx);
        let (enter, normal) = (motion::enter(cx), motion::normal(cx));

        // A page comes in with a fade and an 8px rise (the web's `content-in`, with the rise GPUI
        // can afford); the now-playing view slides up over it and back down (`fly y: 100%`).
        let arrive = motion::arrive("page-in", &page, normal, &enter, window, cx);
        let rise = if still { 0. } else { 8. * (1. - arrive) };
        let np = motion::follow("np", player, motion::slow(cx), enter.clone(), false, window, cx);
        // Untabbed, open side panels take their width off the view from `lg` up.
        // Material You's panels have round corners: there it runs on under the first one's, or the
        // page's plain colour shows in them (#1001).
        let np_inset = now::inset(self.panels.read(cx), window);
        // Enlarged lyrics take the page's plate, and the page is not drawn under them.
        let words = motion::follow(
            "words",
            big && show_lyrics && !player,
            normal,
            enter.clone(),
            false,
            window,
            cx,
        );
        let covered = np.max(words);
        let np_view = (np > 0.)
            .then(|| now::view(&self.now, &self.np_column, &self.room, &self.panels, window, cx));
        self.video(np, false, window, cx);
        // The selection bar of an album, a playlist or the search, and a list's way back to its
        // playing row, above the hover layer like Home's way up.
        let (select_bar, now_pill) = match (&page, &self.detail) {
            (Page::Album(_) | Page::Playlist(_), Some(d)) => {
                let d = d.read(cx);
                (Some(AnyView::from(d.select_bar.clone())), Some(d.now_pill.clone()))
            }
            (Page::Search, _) => {
                (Some(AnyView::from(self.search.read(cx).select_bar.clone())), None)
            }
            _ => (None, None),
        };
        // A playlist's suggestions dock, above the hover layer as well.
        let dock = match (&page, &self.detail) {
            (Page::Playlist(_), Some(d)) => Some(d.read(cx).dock.clone()),
            _ => None,
        };
        let page_view = match (&page, &self.detail) {
            (Page::Search, _) => AnyView::from(self.search.clone()),
            (Page::Library, _) => AnyView::from(self.library.clone()),
            (Page::History, _) => AnyView::from(self.history.clone()),
            (Page::Stats, _) => AnyView::from(self.stats.clone()),
            (Page::Settings, _) => self
                .settings
                .clone()
                .map_or_else(|| AnyView::from(self.home.clone()), AnyView::from),
            (Page::Album(_) | Page::Artist(_) | Page::Playlist(_), Some(d)) => {
                AnyView::from(d.clone())
            }
            (Page::Grid { .. }, _) => {
                self.grid.clone().map_or_else(|| AnyView::from(self.home.clone()), AnyView::from)
            }
            (Page::Folder(_), _) => {
                self.folder.clone().map_or_else(|| AnyView::from(self.home.clone()), AnyView::from)
            }
            (Page::Editor(_), _) => {
                self.editor.clone().map_or_else(|| AnyView::from(self.home.clone()), AnyView::from)
            }
            _ => AnyView::from(self.home.clone()),
        };
        // The page's list for its scrollbar.
        let page_list = match &page {
            Page::Home => Some(self.home.read(cx).list.clone()),
            Page::Search => Some(self.search.read(cx).list.clone()),
            Page::Library => Some(self.library.read(cx).list.clone()),
            Page::History => Some(self.history.read(cx).list.clone()),
            Page::Stats => Some(self.stats.read(cx).list.clone()),
            // It has a bar of its own.
            Page::Settings => None,
            Page::Album(_) | Page::Artist(_) | Page::Playlist(_) => {
                self.detail.as_ref().map(|d| d.read(cx).list.clone())
            }
            Page::Editor(_) => None,
            Page::Grid { .. } => self.grid.as_ref().map(|g| g.read(cx).list.clone()),
            Page::Folder(_) => self.folder.as_ref().map(|f| f.read(cx).list.clone()),
        };
        self.scrolled = page_list.map(|list| {
            let at = list.scroll_px_offset_for_scrollbar().y;
            (page_view.entity_id(), list, at)
        });
        let scrollbar = self
            .scrolled
            .as_ref()
            .filter(|_| covered < 1.)
            .map(|(page, list, _)| scrollbar::over(list, 0., 0.).id(("page-scrollbar", *page)));

        // The plate at the right slides 32px in as it fades (`fly x: 32`), and back out with what
        // it last held.
        let w = f32::from(crate::ui::page_size(window).width);
        let side = frame::side(self.panels.read(cx), playing, w);
        let last = window.use_keyed_state("side-last", cx, |_, _| frame::Side::Queue);
        if let Some(s) = side {
            last.update(cx, |l, _| *l = s);
        }
        let side_t = motion::follow("side-plate", side.is_some(), normal, enter, false, window, cx);
        let slide = if still { 0. } else { 32. * (1. - side_t) };
        // With no room beside the page it lies over it, and a scrim closes it.
        let docks = frame::docks(w);
        let scrim = if docks { 0. } else { side_t };
        let shown = *last.read(cx);
        let side_plate = (side_t > 0.).then(|| {
            let fill = || StyleRefinement::default().size_full();
            let body = match shown {
                frame::Side::Now => {
                    AnyView::from(self.now_side.clone()).cached(fill()).into_any_element()
                }
                frame::Side::Queue => Self::side_panel(
                    t("queue.title"),
                    AnyView::from(self.queue_list.clone()),
                    true,
                    self.side_close("queue-close", |p| p.queue = false, cx),
                    cx,
                )
                .into_any_element(),
                frame::Side::Lyrics => Self::side_panel(
                    t("lyrics.title"),
                    AnyView::from(self.lyrics_view.clone()),
                    false,
                    div()
                        .flex()
                        .child(self.lyrics_size(false, cx))
                        .child(self.side_close("lyrics-close", |p| p.lyrics = false, cx))
                        .into_any_element(),
                    cx,
                )
                .into_any_element(),
            };
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(frame::PANEL_W))
                .left(gpui::auto())
                .mr(px(-slide))
                .opacity(side_t)
                // The page goes on under a plate over it: without this, what it covers still
                // takes the pointer's hovers.
                .occlude()
                .rounded(frame::radius(cx))
                .border_1()
                .border_color(frame::hairline(cx))
                .bg(if docks { frame::plate(cx) } else { bg })
                .when(!docks, |d| d.shadow_2xl())
                .child(body)
        });
        let words_plate = (words > 0.).then(|| {
            let tools = div()
                .flex()
                .child(self.lyrics_size(true, cx))
                .child(self.side_close(
                    "words-close",
                    |p| {
                        p.big = false;
                        p.lyrics = false;
                    },
                    cx,
                ))
                .into_any_element();
            div()
                .absolute()
                .inset_0()
                .opacity(words)
                .occlude()
                .rounded(frame::radius(cx))
                .border_1()
                .border_color(frame::hairline(cx))
                .bg(frame::plate(cx))
                .child(Self::side_panel(
                    t("lyrics.title"),
                    AnyView::from(self.lyrics_view.clone()),
                    false,
                    tools,
                    cx,
                ))
        });
        // What the plates' corners are cut in moves with the ground's fade.
        if backdrop::fading() {
            window.request_animation_frame();
        }
        let field = self.top_search.read(cx).place(window).is_some();
        self.search.update(cx, |s, cx| s.set_top(field, cx));
        let titlebar = self.titlebar(window, cx);

        let page_plate = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(px(frame::page_width(window, cx)))
            .child({
                let origin = cx.global::<Ui>().hover.read(cx).origin.clone();
                gpui::canvas(
                    move |b, _, _| {
                        origin.set(b.origin);
                        keys::PAGE.set(b);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full()
            })
            // Under a view that covers it all, the page is not drawn at all.
            .when(covered < 1., |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(frame::radius(cx))
                        .bg(bg)
                        .opacity(1. - words)
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .relative()
                                .opacity(arrive)
                                // Home's header light, under the page so the page stays cached
                                // while it moves (D58).
                                .when(page == Page::Home, |d| {
                                    d.child(
                                        div()
                                            .absolute()
                                            .top(px(rise))
                                            .left_0()
                                            .size_full()
                                            .child(AnyView::from(self.home.read(cx).sky.clone())),
                                    )
                                })
                                .child(page_view.cached(fill().relative().top(px(rise)))),
                        )
                        // Hovers over the page, under everything that covers it (D24).
                        .child(hover::layer(&cx.global::<Ui>().hover))
                        .children(scrollbar)
                        .when(self.editor.is_some() && matches!(page, Page::Editor(_)), |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .size_0()
                                    .child(AnyView::from(self.playhead.clone())),
                            )
                        })
                        .when(page == Page::Home, |d| {
                            d.child(AnyView::from(self.home.read(cx).up.clone()))
                        })
                        .when_some(select_bar, |d, bar| d.child(AnyView::from(bar)))
                        .when_some(now_pill, |d, pill| d.child(AnyView::from(pill)))
                        .when_some(dock, |d, dock| d.child(AnyView::from(dock))),
                )
            })
            .when(words <= 0. && np < 1., |d| {
                d.child(frame::corners(cx)).child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(frame::radius(cx))
                        .border_1()
                        .border_color(frame::hairline(cx)),
                )
            })
            .children(words_plate);
        let main = div()
            .flex_1()
            .min_w_0()
            .relative()
            .child(page_plate)
            .when(np > 0., |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right(px(np_inset))
                        .h_full()
                        .top(relative(if still { 0. } else { 1. - np }))
                        .opacity(np)
                        .flex()
                        .flex_col()
                        .children(np_view),
                )
                .child(div().absolute().size_0().child(AnyView::from(self.picture.clone())))
                .child(div().absolute().size_0().child(AnyView::from(self.flash.clone())))
            })
            .when(scrim > 0., |d| {
                let panels = self.panels.clone();
                d.child(
                    div()
                        .id("panel-scrim")
                        .absolute()
                        .inset_0()
                        .rounded(frame::radius(cx))
                        .bg(gpui::black().opacity(0.4 * scrim))
                        .on_click(move |_, _, cx| {
                            panels.update(cx, |p, cx| {
                                p.queue = false;
                                p.lyrics &= p.big;
                                cx.notify();
                            })
                        }),
                )
            })
            .children(side_plate);

        self.root(frame, fg, cx)
            .child(crate::probe::mark())
            .child(div().absolute().inset_0().child(
                AnyView::from(self.backdrop.clone()).cached(StyleRefinement::default().size_full()),
            ))
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(frame::GAP))
                    .flex()
                    .gap(px(frame::GAP))
                    .child(
                        AnyView::from(self.sidebar.clone()).cached(
                            StyleRefinement::default()
                                .w(px(sidebar::plate_w(window)))
                                .h_full()
                                .flex_none(),
                        ),
                    )
                    .child(main),
            )
            .child(div().flex_none().h(px(frame::FOOT_H)).w_full().child(
                AnyView::from(self.bar.clone()).cached(StyleRefinement::default().size_full()),
            ))
            .child(AnyView::from(self.recap_offer.clone()))
            .children(self.panels.read(cx).recap.clone().map(|recap| {
                div()
                    .absolute()
                    .top(px(stats::recap::TOP))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(AnyView::from(recap))
            }))
            .child(AnyView::from(self.update_banner.clone()))
            .child(AnyView::from(self.zoom_bubble.clone()))
            .child(zoom::gestures())
            .child(motion::smooth_wheel())
            .child(AnyView::from(self.autoscroll.clone()))
            .child(crate::probe::end())
    }
}

#[cfg(test)]
mod tests {
    use super::{Panels, Tab};

    #[test]
    fn panels_follow_the_tabbed_rules() {
        let mut p = Panels { queue: true, side: false, ..Default::default() };
        assert!(p.show_queue() && p.queue_lit());
        // The view opens: the panel steps aside, the bar's buttons switch its tabs.
        p.set_player(true);
        assert!(!p.show_queue() && p.queue_lit() && p.wants_lyrics());
        p.toggle_lyrics();
        assert_eq!(p.tab, Tab::Lyrics);
        assert!(!p.lyrics);
        p.open_lyrics();
        assert!(p.big);
        p.toggle_queue();
        assert!(!p.big, "nothing to enlarge on the queue tab");
        p.open_lyrics();
        assert!(p.back() && !p.big && p.player);
        assert!(p.back() && !p.player);
        // The panel comes back as it was.
        assert!(p.show_queue() && !p.back());
        assert!(!p.wants_lyrics());
        p.toggle_lyrics();
        assert!(p.show_lyrics() && p.wants_lyrics());
    }

    #[test]
    fn the_view_fetches_lyrics_only_where_it_shows_them() {
        let mut p = Panels { cover: false, ..Default::default() };
        p.set_player(true);
        assert!(!p.wants_lyrics(), "the queue tab and no line under the cover");
        p.set_tab(Tab::Lyrics);
        assert!(p.wants_lyrics());
        p.set_tab(Tab::Queue);
        p.cover = true;
        assert!(p.wants_lyrics(), "the line under the cover");
        p.classic = true;
        assert!(!p.wants_lyrics(), "the classic layout has no line under its cover");
    }

    #[test]
    fn untabbed_panels_stay_over_the_view() {
        let mut p = Panels { queue: true, untabbed: true, ..Default::default() };
        p.set_player(true);
        assert!(p.show_queue() && p.queue_lit());
        p.toggle_queue();
        assert!(!p.queue && !p.show_queue() && !p.queue_lit());
        p.open_lyrics();
        assert!(p.show_lyrics() && !p.big && p.tab == Tab::Queue);
    }
}
