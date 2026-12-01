//! Notices a main or mini window whose web process died or hung, says so in `topify.log`, and
//! gives the window back (#807).
//!
//! "The window froze, music kept playing" only says this process and mpv are fine. Four different
//! failures look like that from outside, and before this none of them wrote a line:
//!
//! 1. the web process died (crash, OOM kill, fd exhaustion): `web-process-terminated`;
//! 2. it is alive with its main thread stuck: `is-web-process-responsive` goes false, which WebKit
//!    mostly checks while it waits on input, so an untouched window may only trip it on a click;
//! 3. it runs but no frame reaches the screen: the page's own frame probe (`ui/src/lib/errlog.ts`);
//! 4. this process's GTK main thread is blocked: the stamp the health thread posts every 5 s.
//!
//! 1 and 2 reload the page at the app root, at most [`Budget::MAX`] times per window in
//! [`Budget::WINDOW`], and leave a [`WebRecovery`] for the page to tell the user about: a reload is
//! a fallback and is never silent. `TOPIFY_WEB_RECOVERY=0` keeps the logging and drops the reload
//! and the kill, so a stuck process can be captured with `ui/perf/freezedump.sh` or gdb.
//!
//! That is Linux (WebKitGTK). Windows (WebView2) hears of 1 and 2 through one event,
//! `ProcessFailed` (the `win` module below). 1 it answers the same way, under the same budget and
//! the same switch. 2 it does not answer by itself: it asks the user, in a native box, whether to
//! reload the window or keep waiting, one question per window at a time, and a reload the user
//! chose is outside the budget. A window that is waited for is checked on half a minute later, and
//! asked about again if it still does not answer. 3 is the page's own on every platform; the
//! health thread and its `/proc` lines are Linux only. The recovery slot and its command exist on
//! every platform so the page needs no platform check: on macOS the slot simply stays empty.

use std::sync::Mutex;

use serde::Serialize;

/// Why a window was reloaded, for the notice the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RecoveryReason {
    /// The web process crashed or went over its memory limit.
    Crashed,
    /// It stopped responding and was killed here.
    Unresponsive,
}

/// The last reload, waiting for the main window's page to pick it up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebRecovery {
    pub reason: RecoveryReason,
    /// The window's label, `main` or `mini`.
    pub window: String,
}

/// One slot in managed state, latest wins. Filled before the page is reloaded, so the reloaded
/// page's first `take_web_recovery` cannot miss it.
#[derive(Default)]
pub struct RecoverySlot(Mutex<Option<WebRecovery>>);

impl RecoverySlot {
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
    pub fn put(&self, r: WebRecovery) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    }

    pub fn take(&self) -> Option<WebRecovery> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

#[cfg(target_os = "linux")]
pub use linux::{log_fd_limit, spawn, watch};
#[cfg(windows)]
pub use win::watch;

/// What the Linux and the Windows recovery have in common: the switch, the budget and the way
/// back to Home.
#[cfg(any(target_os = "linux", windows))]
mod shared {
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Manager};

    /// The engine's name, at the head of its log lines.
    #[cfg(target_os = "linux")]
    const ENGINE: &str = "webkit";
    #[cfg(windows)]
    const ENGINE: &str = "webview2";

    pub(super) fn uptime_min() -> u64 {
        crate::uptime().map_or(0, |d| d.as_secs() / 60)
    }

    /// Off with `TOPIFY_WEB_RECOVERY=0`: no reload, no kill, the logging stays.
    pub(super) fn recovery_enabled() -> bool {
        std::env::var("TOPIFY_WEB_RECOVERY").as_deref() != Ok("0")
    }

    /// What a reload request gets from a window's [`Budget`].
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Take {
        Allowed,
        /// Over budget. `first` is true once per spell, for the one warning.
        Spent {
            first: bool,
        },
    }

    /// At most [`Budget::MAX`] reloads per window in any [`Budget::WINDOW`]: a page that crashes
    /// its web process on load would otherwise reload forever.
    #[derive(Default)]
    pub(super) struct Budget {
        reloads: VecDeque<Instant>,
        warned: bool,
    }

    impl Budget {
        pub const MAX: usize = 3;
        pub const WINDOW: Duration = Duration::from_secs(10 * 60);

        pub fn take(&mut self, now: Instant) -> Take {
            while self.reloads.front().is_some_and(|t| now.duration_since(*t) >= Self::WINDOW) {
                self.reloads.pop_front();
            }
            if self.reloads.len() < Self::MAX {
                self.reloads.push_back(now);
                self.warned = false;
                return Take::Allowed;
            }
            let first = !self.warned;
            self.warned = true;
            Take::Spent { first }
        }
    }

    thread_local! {
        /// Per window label, on the main thread, so a mini player opened again keeps its count.
        static BUDGETS: RefCell<HashMap<String, Budget>> = RefCell::new(HashMap::new());
    }

    pub(super) fn budget_allows(label: &str) -> bool {
        let take = BUDGETS
            .with(|b| b.borrow_mut().entry(label.to_owned()).or_default().take(Instant::now()));
        match take {
            Take::Allowed => true,
            Take::Spent { first } => {
                if first {
                    tracing::warn!(
                        window = %label,
                        "{ENGINE}: recovery budget spent ({} reloads in {} min), leaving the window alone",
                        Budget::MAX,
                        Budget::WINDOW.as_secs() / 60
                    );
                }
                false
            }
        }
    }

    /// `scheme://host[:port]/` of a page URI: the app's root, which is Home.
    pub(super) fn app_root(uri: &str) -> Option<String> {
        let (scheme, rest) = uri.split_once("://")?;
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        (!scheme.is_empty() && !host.is_empty()).then(|| format!("{scheme}://{host}/"))
    }

    /// Takes the native video picture down the way the page does when it closes the view, so it
    /// does not sit under the new page until `IDLE_GRACE`.
    pub(super) fn hide_native_video(app: &AppHandle) {
        let Some(state) = app.try_state::<Arc<crate::state::AppState>>() else { return };
        let (app, state) = (app.clone(), state.inner().clone());
        tauri::async_runtime::spawn(async move {
            #[cfg(target_os = "linux")]
            crate::nativevideo::set_rect(&app, state, None, None).await;
            #[cfg(windows)]
            crate::nativevideo::set_rect(&app, state, None, 1.0).await;
        });
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::LazyLock;
    use std::time::{Duration, Instant};

    use gtk::glib::{self, prelude::*};
    use tauri::{AppHandle, Emitter, Manager};
    use webkit2gtk::{WebProcessTerminationReason, WebView, WebViewExt};

    use super::shared::{app_root, budget_allows, hide_native_video, recovery_enabled, uptime_min};
    use super::{RecoveryReason, RecoverySlot, WebRecovery};

    /// The first health line, then one every [`HEALTH_EVERY`].
    const HEALTH_FIRST: Duration = Duration::from_secs(120);
    const HEALTH_EVERY: Duration = Duration::from_secs(15 * 60);
    /// How often the health thread wakes, and posts a stamp to the GTK main thread.
    const TICK: Duration = Duration::from_secs(5);
    /// A stamp that has not run for this long is a stalled GTK main thread.
    const STALL: Duration = Duration::from_secs(10);
    /// How long a web process may stay unresponsive before it is killed and the page reloaded.
    const HUNG: Duration = Duration::from_secs(15);
    /// A WebKit process holding more fds than this gets its fds bucketed by kind in the line.
    const MANY_FDS: usize = 1000;
    /// How far up the parent chain a WebKit process may sit from us (bwrap goes in between).
    const MAX_HOPS: usize = 4;

    /// Logs the open-file limit once. `raise_fd_limit` runs before logging exists, so its own
    /// line never reaches the file, and a freeze from fd exhaustion is judged against this.
    pub fn log_fd_limit() {
        let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: takes a pointer to a live, fully initialised `rlimit`.
        if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } == 0 {
            tracing::info!(soft = lim.rlim_cur, hard = lim.rlim_max, "open-file limit");
        }
    }

    // --- The health thread -----------------------------------------------------------------------

    /// When the last stamp ran on the GTK main thread, in ms since [`EPOCH`].
    static RAN_MS: AtomicU64 = AtomicU64::new(0);
    static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

    fn now_ms() -> u64 {
        EPOCH.elapsed().as_millis() as u64
    }

    /// Starts the health thread: a plain std thread, so it still logs while the GTK main thread
    /// or the async runtime is stuck. Health lines at 2 min and then every 15; a stamp posted to
    /// the GTK main thread every 5 s, and a warning when one has waited over 10 s. `Instant` is
    /// monotonic and stops across a suspend, so a resume does not read as a stall.
    pub fn spawn(app: AppHandle) {
        let res = std::thread::Builder::new().name("webhealth".into()).spawn(move || {
            let _ = *EPOCH;
            let mut next_health = Instant::now() + HEALTH_FIRST;
            // When the stamp waiting to run was posted, in ms since EPOCH.
            let mut posted: Option<u64> = None;
            let mut stalled = false;
            loop {
                std::thread::sleep(TICK);
                let now = now_ms();
                if let Some(at) = posted {
                    let ran = RAN_MS.load(Ordering::Relaxed);
                    if ran >= at {
                        if stalled {
                            let secs = (ran - at) / 1000;
                            tracing::info!(secs, "gtk main thread running again");
                            stalled = false;
                        }
                        posted = None;
                    } else if !stalled && now - at > STALL.as_millis() as u64 {
                        stalled = true;
                        let secs = (now - at) / 1000;
                        tracing::warn!(secs, "gtk main thread stalled");
                        log_health();
                    }
                }
                // One stamp in flight at a time, so a long stall does not queue hundreds.
                if posted.is_none() {
                    posted = Some(now);
                    let _ = app.run_on_main_thread(|| RAN_MS.store(now_ms(), Ordering::Relaxed));
                }
                if Instant::now() >= next_health {
                    next_health = Instant::now() + HEALTH_EVERY;
                    log_health();
                }
            }
        });
        if let Err(e) = res {
            tracing::warn!(error = %e, "webhealth: could not start the health thread");
        }
    }

    /// A health line from a short-lived thread, for callers on the GTK main thread: reading /proc
    /// for every process is not long, but it is not that thread's job.
    fn log_health_soon() {
        let _ = std::thread::Builder::new().name("webhealth-line".into()).spawn(log_health);
    }

    /// `webhealth uptime_min=.. app_rss_mb=.. app_fds=.. webkit=[web <pid> rss_mb=.. ..; net ..]`
    fn log_health() {
        let me = std::process::id();
        let app = read_status(me).unwrap_or_default();
        let procs = webkit_procs(me);
        tracing::info!("{}", health_line(uptime_min(), app.rss_kb, count_fds(me), procs));
    }

    // --- /proc ----------------------------------------------------------------------------------

    /// What a health line needs from `/proc/<pid>/stat`.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct Stat {
        pub comm: String,
        pub ppid: u32,
        /// utime + stime, in clock ticks.
        pub cpu_ticks: u64,
    }

    /// Parses `/proc/<pid>/stat`. The comm sits in parentheses and may hold anything, spaces and
    /// parentheses included, so it runs to the *last* `)` and the numbered fields start after it.
    pub(super) fn parse_stat(text: &str) -> Option<Stat> {
        let open = text.find('(')?;
        let close = text.rfind(')')?;
        let comm = text.get(open + 1..close)?.to_owned();
        // Field 3 (state) is the first after the comm: ppid is field 4, utime 14, stime 15.
        let rest: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
        let field = |n: usize| rest.get(n - 3).and_then(|v| v.parse::<u64>().ok());
        Some(Stat {
            comm,
            ppid: u32::try_from(field(4)?).ok()?,
            cpu_ticks: field(14)? + field(15)?,
        })
    }

    #[derive(Debug, Default, PartialEq, Eq)]
    pub(super) struct Status {
        pub rss_kb: u64,
        pub threads: u32,
    }

    /// Parses `VmRSS` and `Threads` out of `/proc/<pid>/status`. A zombie has no `VmRSS`: 0.
    pub(super) fn parse_status(text: &str) -> Status {
        let mut s = Status::default();
        for line in text.lines() {
            let num = |v: &str| v.split_whitespace().next().and_then(|n| n.parse::<u64>().ok());
            if let Some(v) = line.strip_prefix("VmRSS:") {
                s.rss_kb = num(v).unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("Threads:") {
                s.threads = num(v).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
            }
        }
        s
    }

    /// `web`, `net` or `gpu` from a WebKit process's comm (15 chars at most, so cut short).
    pub(super) fn kind_label(comm: &str) -> &'static str {
        if comm.starts_with("WebKitWebProces") {
            "web"
        } else if comm.starts_with("WebKitNetworkP") {
            "net"
        } else if comm.starts_with("WebKitGPUProces") {
            "gpu"
        } else {
            "other"
        }
    }

    fn kind_rank(kind: &str) -> u8 {
        match kind {
            "web" => 0,
            "net" => 1,
            "gpu" => 2,
            _ => 3,
        }
    }

    /// An fd's `readlink` target with its number taken off, so fds of one kind share a bucket:
    /// `socket:[4711]` is `socket:`, `/dev/dri/renderD128` is `/dev/dri/renderD`, and
    /// `anon_inode:sync_file` stays as it is (as `ui/perf/freezedump.sh` buckets them). A bracket
    /// that holds a name rather than an inode (`anon_inode:[eventfd]`) is the kind, so it stays.
    pub(super) fn fd_kind(target: &str) -> &str {
        let inode = target
            .strip_suffix(']')
            .and_then(|t| t.rfind('[').map(|i| (i, &t[i + 1..])))
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let t = inode.map_or(target, |(i, _)| &target[..i]);
        t.trim_end_matches(|c: char| c.is_ascii_digit())
    }

    /// The `n` biggest buckets, `kind:count` joined by commas, biggest first.
    pub(super) fn top_fd_kinds<'a>(targets: impl IntoIterator<Item = &'a str>, n: usize) -> String {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for t in targets {
            *counts.entry(fd_kind(t)).or_default() += 1;
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        counts.iter().take(n).map(|(k, c)| format!("{k}:{c}")).collect::<Vec<_>>().join(",")
    }

    /// Whether `pid`'s parent chain reaches `root` within [`MAX_HOPS`].
    pub(super) fn descends_from(pid: u32, root: u32, parents: &HashMap<u32, u32>) -> bool {
        let mut p = pid;
        for _ in 0..MAX_HOPS {
            match parents.get(&p) {
                Some(&parent) if parent == root => return true,
                Some(&parent) if parent > 1 => p = parent,
                _ => return false,
            }
        }
        false
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(super) struct WebProc {
        pub kind: &'static str,
        pub pid: u32,
        pub rss_kb: u64,
        pub fds: usize,
        pub threads: u32,
        pub cpu_s: u64,
        pub fd_kinds: Option<String>,
    }

    /// The health line. WebKit processes grouped `web`, `net`, `gpu`, biggest RSS first within a
    /// kind: WebKitGTK 4.1 gives no pid per view, and the main window's is almost always the
    /// biggest `web`.
    pub(super) fn health_line(
        uptime_min: u64,
        app_rss_kb: u64,
        app_fds: usize,
        mut procs: Vec<WebProc>,
    ) -> String {
        procs.sort_by(|a, b| {
            kind_rank(a.kind).cmp(&kind_rank(b.kind)).then(b.rss_kb.cmp(&a.rss_kb))
        });
        let mut out = format!(
            "webhealth uptime_min={uptime_min} app_rss_mb={} app_fds={app_fds} webkit=[",
            app_rss_kb / 1024
        );
        for (i, p) in procs.iter().enumerate() {
            if i > 0 {
                out.push_str("; ");
            }
            let _ = write!(
                out,
                "{} {} rss_mb={} fds={} thr={} cpu_s={}",
                p.kind,
                p.pid,
                p.rss_kb / 1024,
                p.fds,
                p.threads,
                p.cpu_s
            );
            if let Some(k) = &p.fd_kinds {
                let _ = write!(out, " fd_kinds={k}");
            }
        }
        out.push(']');
        out
    }

    fn read_status(pid: u32) -> Option<Status> {
        std::fs::read_to_string(format!("/proc/{pid}/status")).ok().map(|t| parse_status(&t))
    }

    fn count_fds(pid: u32) -> usize {
        std::fs::read_dir(format!("/proc/{pid}/fd")).map_or(0, |d| d.count())
    }

    fn clk_tck() -> u64 {
        // SAFETY: no arguments, returns a constant.
        let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if t > 0 {
            t as u64
        } else {
            100
        }
    }

    /// Every WebKit process under us, read from /proc.
    fn webkit_procs(me: u32) -> Vec<WebProc> {
        let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
        let mut parents = HashMap::new();
        let mut webkit = Vec::new();
        for entry in dir.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            let Some(stat) = std::fs::read_to_string(entry.path().join("stat"))
                .ok()
                .and_then(|t| parse_stat(&t))
            else {
                continue;
            };
            parents.insert(pid, stat.ppid);
            if stat.comm.starts_with("WebKit") {
                webkit.push((pid, stat));
            }
        }
        let tck = clk_tck();
        webkit
            .into_iter()
            .filter(|(pid, _)| descends_from(*pid, me, &parents))
            .map(|(pid, stat)| {
                let status = read_status(pid).unwrap_or_default();
                let fds = count_fds(pid);
                let fd_kinds = (fds > MANY_FDS).then(|| {
                    let targets: Vec<String> = std::fs::read_dir(format!("/proc/{pid}/fd"))
                        .map(|d| {
                            d.flatten()
                                .filter_map(|e| std::fs::read_link(e.path()).ok())
                                .map(|p| p.to_string_lossy().into_owned())
                                .collect()
                        })
                        .unwrap_or_default();
                    top_fd_kinds(targets.iter().map(String::as_str), 3)
                });
                WebProc {
                    kind: kind_label(&stat.comm),
                    pid,
                    rss_kb: status.rss_kb,
                    fds,
                    threads: status.threads,
                    cpu_s: stat.cpu_ticks / tck,
                    fd_kinds,
                }
            })
            .collect()
    }

    // --- Recovery -------------------------------------------------------------------------------

    /// One watched window. Held by its view's signal handlers, and holds no view itself.
    struct Watch {
        app: AppHandle,
        label: String,
        /// This module asked WebKit for the kill, so the `TerminatedByApi` that follows is ours
        /// and not #728's.
        killing: Cell<bool>,
        /// When the web process stopped responding, while it has not answered since.
        since: Cell<Option<Instant>>,
        /// The pending [`HUNG`] check.
        check: RefCell<Option<glib::SourceId>>,
    }

    impl Watch {
        fn cancel_check(&self) {
            if let Some(id) = self.check.take() {
                id.remove();
            }
        }
    }

    /// Watches a main or mini window's web process. Called once per webview, from `tune_webview`.
    pub fn watch(win: &tauri::WebviewWindow) {
        let (app, label) = (win.app_handle().clone(), win.label().to_owned());
        let res = win.with_webview(move |wv| {
            let w = Rc::new(Watch {
                app,
                label,
                killing: Cell::new(false),
                since: Cell::new(None),
                check: RefCell::new(None),
            });
            let view = wv.inner();
            let on_end = w.clone();
            view.connect_web_process_terminated(move |view, reason| {
                terminated(&on_end, view, reason)
            });
            view.connect_is_web_process_responsive_notify(move |view| responsive_changed(&w, view));
        });
        if let Err(e) = res {
            tracing::warn!(error = %e, "webhealth: could not watch the webview");
        }
    }

    fn terminated(w: &Watch, view: &WebView, reason: WebProcessTerminationReason) {
        let ours = w.killing.replace(false);
        let (label, recovery) = match reason {
            WebProcessTerminationReason::Crashed => ("crashed", RecoveryReason::Crashed),
            WebProcessTerminationReason::ExceededMemoryLimit => {
                ("memory-limit", RecoveryReason::Crashed)
            }
            WebProcessTerminationReason::TerminatedByApi => ("api", RecoveryReason::Unresponsive),
            _ => ("unknown", RecoveryReason::Crashed),
        };
        // A kill someone else asked for (#728's page rebuild) is theirs to answer.
        if reason == WebProcessTerminationReason::TerminatedByApi && !ours {
            return;
        }
        w.cancel_check();
        w.since.set(None);
        tracing::warn!(
            window = %w.label,
            reason = label,
            uptime_min = uptime_min(),
            "webkit: web process terminated"
        );
        log_health_soon();
        if !recovery_enabled() {
            tracing::warn!(window = %w.label, "webkit: TOPIFY_WEB_RECOVERY=0, not reloading");
            return;
        }
        // Our own kill was counted when it was decided on.
        if ours || budget_allows(&w.label) {
            reload(w, view, recovery);
        }
    }

    fn responsive_changed(w: &Rc<Watch>, view: &WebView) {
        if view.is_web_process_responsive() {
            w.cancel_check();
            if let Some(t) = w.since.take() {
                let secs = t.elapsed().as_secs();
                tracing::info!(window = %w.label, secs, "webkit: web process responding again");
            }
            return;
        }
        if w.since.get().is_some() {
            return;
        }
        w.since.set(Some(Instant::now()));
        tracing::warn!(window = %w.label, "webkit: web process stopped responding");
        log_health_soon();
        w.cancel_check();
        let (w2, weak) = (w.clone(), view.downgrade());
        let id = glib::timeout_add_local_once(HUNG, move || {
            w2.check.take(); // fired: nothing left to remove
            if let Some(view) = weak.upgrade() {
                still_hung(&w2, &view);
            }
        });
        *w.check.borrow_mut() = Some(id);
    }

    fn still_hung(w: &Watch, view: &WebView) {
        let Some(since) = w.since.get() else { return };
        if view.is_web_process_responsive() {
            return;
        }
        let secs = since.elapsed().as_secs();
        tracing::warn!(window = %w.label, secs, "webkit: web process still not responding");
        if !recovery_enabled() {
            tracing::warn!(window = %w.label, "webkit: TOPIFY_WEB_RECOVERY=0, leaving it hung");
            return;
        }
        if !budget_allows(&w.label) {
            return;
        }
        w.since.set(None);
        w.killing.set(true);
        tracing::warn!(window = %w.label, "webkit: killing the web process to reload the page");
        // `terminated` gets the TerminatedByApi and reloads.
        view.terminate_web_process();
    }

    /// Loads the app root in a view whose web process is gone. The notice goes into the slot
    /// first, so the reloaded page finds it on boot, then the load, then the event for a main
    /// window that is still alive (a mini player recovery).
    fn reload(w: &Watch, view: &WebView, reason: RecoveryReason) {
        let Some(root) = view.uri().as_deref().and_then(app_root) else {
            tracing::warn!(window = %w.label, "webkit: no URI to reload the page with");
            return;
        };
        if let Some(slot) = w.app.try_state::<RecoverySlot>() {
            slot.put(WebRecovery { reason, window: w.label.clone() });
        }
        if w.label == "main" {
            hide_native_video(&w.app);
        }
        view.load_uri(&root);
        let _ = w.app.emit_to("main", "web-recovered", ());
        tracing::info!(window = %w.label, ?reason, %root, "webkit: page reloaded");
    }
}

#[cfg(windows)]
mod win {
    use std::borrow::Cow;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{
        take_pwstr, ContentLoadingEventHandler, ExecuteScriptCompletedHandler,
        GetProcessExtendedInfosCompletedHandler, ProcessFailedEventHandler,
    };
    use windows::core::{w, Interface, BOOL, HSTRING, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_FOUND, E_POINTER};
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    use super::shared::{app_root, budget_allows, hide_native_video, recovery_enabled, uptime_min};
    use super::{RecoveryReason, RecoverySlot, WebRecovery};

    /// A `RenderProcessUnresponsive` this long after the one before is logged again, and that is
    /// all the gap decides. WebView2 is documented to raise the event every few seconds while a
    /// process does not answer, and has none for one that answers again: a hang is over when its
    /// process exits, when its page answers a check, or when a page loads.
    const LOG_GAP: Duration = Duration::from_secs(10);
    /// How long "Keep waiting" keeps the question away, and how long after it the window is
    /// checked on.
    const ASK_AGAIN: Duration = Duration::from_secs(30);
    /// How long a window that is checked on has to answer before it is asked about again. A
    /// page that is back runs the check's script within milliseconds.
    const PROBE_WAIT: Duration = Duration::from_secs(5);
    /// How long after a kill the exit that follows still counts as that kill's. It comes within
    /// milliseconds: one that comes later is the process dying by itself, a crash of its own,
    /// and none at all by then is a kill that hit some other process.
    const KILL_GRACE: Duration = Duration::from_secs(30);

    /// The question's buttons. English only, like the tray menu.
    const RELOAD: &str = "Reload";
    const KEEP_WAITING: &str = "Keep waiting";

    /// The question about the window labelled `label`.
    pub(super) fn question(label: &str) -> &'static str {
        if label == crate::mini::LABEL {
            "Topify's mini player is not responding. Your music keeps playing."
        } else {
            "Topify's window is not responding. Your music keeps playing."
        }
    }

    // --- What an event asks for -----------------------------------------------------------------

    /// What a `ProcessFailed` event asks of this module.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Action {
        /// The main frame's render process is gone and the page with it: load it again.
        Reload,
        /// It is alive and does not answer input: ask the user whether to reload the window.
        Hung,
        /// The browser process is gone and every webview of the app with it. A closed WebView2
        /// cannot be navigated, only built again, and nothing here builds a window.
        Dead,
        /// WebView2 starts the process again by itself (GPU, utility, sandbox helper), or the
        /// page is still up without it (a subframe's renderer).
        LogOnly,
    }

    pub(super) fn action_for(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Action {
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Action::Reload,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => Action::Hung,
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Action::Dead,
            _ => Action::LogOnly,
        }
    }

    /// The failure kind as the log names it. One these bindings do not know keeps its number.
    pub(super) fn kind_label(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Cow<'static, str> {
        Cow::Borrowed(match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "browser-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "render-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "render-unresponsive",
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => "frame-render-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED => "utility-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED => {
                "sandbox-helper-exited"
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "gpu-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_PLUGIN_PROCESS_EXITED => "ppapi-plugin-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_BROKER_PROCESS_EXITED => "ppapi-broker-exited",
            COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED => "unknown-exited",
            other => return Cow::Owned(format!("other({})", other.0)),
        })
    }

    /// The failure reason as the log names it, likewise.
    pub(super) fn reason_label(reason: COREWEBVIEW2_PROCESS_FAILED_REASON) -> Cow<'static, str> {
        Cow::Borrowed(match reason {
            COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED => "unexpected",
            COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE => "unresponsive",
            COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => "terminated",
            COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => "crashed",
            COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => "launch-failed",
            COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => "out-of-memory",
            COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED => "profile-deleted",
            other => return Cow::Owned(format!("other({})", other.0)),
        })
    }

    /// Whether a kill this module asked for at `killed` is still on its way at `now`.
    fn kill_pending(killed: Option<Instant>, now: Instant) -> bool {
        killed.is_some_and(|at| now.duration_since(at) < KILL_GRACE)
    }

    /// What the exit of the main frame's render process calls for.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum OnExit {
        Reload(RecoveryReason),
        /// `TOPIFY_WEB_RECOVERY=0`.
        Disabled,
        /// The window has had its reloads for now.
        OverBudget,
    }

    /// `killed` is when this module killed the process, if it did: the exit that follows such a
    /// kill is the reload the user chose, so the budget is not asked.
    /// `budget` takes a reload out of the window's budget and says whether there was one.
    pub(super) fn on_exit(
        killed: Option<Instant>,
        now: Instant,
        enabled: bool,
        budget: impl FnOnce() -> bool,
    ) -> OnExit {
        if kill_pending(killed, now) {
            OnExit::Reload(RecoveryReason::Unresponsive)
        } else if !enabled {
            OnExit::Disabled
        } else if budget() {
            OnExit::Reload(RecoveryReason::Crashed)
        } else {
            OnExit::OverBudget
        }
    }

    /// What one `RenderProcessUnresponsive` event calls for.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct OnHang {
        /// Say so in the log: it is the first in [`LOG_GAP`].
        pub log: bool,
        /// Ask the user whether to reload the window.
        pub ask: bool,
    }

    /// `asking` is a question on screen for the window, beside which no second one goes up, and
    /// `killing` an answer to it being carried out. `wait_until` is how long "Keep waiting" keeps
    /// the question away, and `last` when the event before this one came.
    pub(super) fn on_unresponsive(
        enabled: bool,
        asking: bool,
        killing: bool,
        wait_until: Option<Instant>,
        last: Option<Instant>,
        now: Instant,
    ) -> OnHang {
        // On its way out: its exit is what comes next.
        if killing {
            return OnHang { log: false, ask: false };
        }
        OnHang {
            log: !last.is_some_and(|at| now.duration_since(at) < LOG_GAP),
            ask: enabled && !asking && !wait_until.is_some_and(|until| now < until),
        }
    }

    /// What the answer to the question calls for.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum OnAnswer {
        /// Kill the render process, and load the page again when it has exited.
        Kill,
        /// Leave the window as it is, and check on it later.
        Wait(Check),
        /// Nothing: the page answers again, so there is nothing to reload or to wait for.
        Ignored,
    }

    /// A check on a window that is being waited for: whether it answers again, [`ASK_AGAIN`]
    /// after the user chose to wait or a kill came to nothing.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct Check {
        started: Instant,
        /// [`Hang::since`] of the hang it is for.
        hang: Instant,
    }

    /// A step in a check.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Step {
        /// The wait is over, time to see whether the page answers.
        Due,
        /// The probe's script could not even be sent.
        Unsent,
        /// The page ran the probe's script.
        Answered,
        /// It had not by [`PROBE_WAIT`].
        TimedOut,
    }

    /// What a step of a check calls for.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum OnCheck {
        /// Send the page a script to run.
        Probe,
        /// It is still hung: ask the user again.
        Ask,
        /// It answers again: the hang is over. `reloaded` if that is a reload that was queued
        /// behind it coming true, with its notice now due.
        Over {
            reloaded: bool,
        },
        Nothing,
    }

    /// Where a window's hang stands. Plain data: every turn it takes is one of the methods
    /// below, which only say what is to be done about it.
    #[derive(Debug, Default)]
    pub(super) struct Hang {
        /// The first `RenderProcessUnresponsive` of the hang going on, which also tells it from
        /// the one before and the one after. `None` while the page answers, as far as anything
        /// has said.
        since: Option<Instant>,
        /// The latest `RenderProcessUnresponsive`, for [`LOG_GAP`].
        last: Option<Instant>,
        /// A question is on screen. It stays there until the user answers it, whatever becomes
        /// of the hang it was put up for, and no second one goes up beside it.
        asking: bool,
        /// "Keep waiting" was the answer: no question before this.
        wait_until: Option<Instant>,
        /// When the render process was killed for the user, so the exit that follows is the
        /// reload they chose and not a crash.
        killed: Option<Instant>,
        /// The check the hang is waiting on, by when it was started.
        check: Option<Instant>,
        /// The kill came to nothing and a load of the page was queued behind the hung process
        /// instead: a reload that has not happened yet, and whose notice is owed for when it
        /// does. Not set for a load that could not be queued, which owes nothing.
        queued: bool,
    }

    impl Hang {
        /// The hang is over, or the webview it was in is. A question on screen outlives both.
        fn over(&mut self) {
            *self = Self { asking: self.asking, ..Self::default() };
        }

        /// The window got a webview built again, with a page that answers.
        pub(super) fn new_webview(&mut self) {
            self.over();
        }

        /// A `RenderProcessUnresponsive` event.
        pub(super) fn unresponsive(&mut self, enabled: bool, now: Instant) -> OnHang {
            let killing = kill_pending(self.killed, now);
            let on =
                on_unresponsive(enabled, self.asking, killing, self.wait_until, self.last, now);
            self.since.get_or_insert(now);
            self.last = Some(now);
            self.asking |= on.ask;
            on
        }

        /// The user answered the question on screen. Whichever hang put it up, the answer is
        /// taken for the window as it is now.
        pub(super) fn answered(&mut self, reload: bool, now: Instant) -> OnAnswer {
            self.asking = false;
            if self.since.is_none() {
                OnAnswer::Ignored
            } else if reload {
                self.killed = Some(now);
                OnAnswer::Kill
            } else {
                OnAnswer::Wait(self.wait(now))
            }
        }

        /// The question keeps away for [`ASK_AGAIN`], and the check that is returned is due then.
        fn wait(&mut self, now: Instant) -> Check {
            self.wait_until = Some(now + ASK_AGAIN);
            self.check = Some(now);
            Check { started: now, hang: *self.since.get_or_insert(now) }
        }

        /// The kill asked for at the user's word did not happen. The window is checked on like
        /// one that is waited for, and the page loaded over the hung process meanwhile, if that
        /// can be done ([`Self::reload_queued`]).
        pub(super) fn not_killed(&mut self, now: Instant) -> Check {
            self.killed = None;
            self.wait(now)
        }

        /// That load was taken by WebView2, to happen once the process answers again.
        pub(super) fn reload_queued(&mut self) {
            self.queued = true;
        }

        /// [`KILL_GRACE`] after the "Reload" answered at `killed`: if no exit has followed it and
        /// no failure was heard of, the kill hit some other process or was never even tried,
        /// which comes to the same as [`Self::not_killed`].
        pub(super) fn kill_missed(&mut self, killed: Instant, now: Instant) -> Option<Check> {
            (self.killed == Some(killed)).then(|| self.not_killed(now))
        }

        /// A step of `check`.
        pub(super) fn checked(&mut self, check: Check, step: Step, now: Instant) -> OnCheck {
            // The process went away or answered since, and what came after is not this check's.
            if self.since != Some(check.hang) {
                return OnCheck::Nothing;
            }
            // On its way out: the exit ends the hang, and has to find the kill it follows.
            if kill_pending(self.killed, now) {
                return OnCheck::Nothing;
            }
            // However late, even with the question up again: the page ran the script.
            if step == Step::Answered {
                let reloaded = self.queued;
                self.over();
                return OnCheck::Over { reloaded };
            }
            // One check at a time, and one question.
            if self.check != Some(check.started) || self.asking {
                return OnCheck::Nothing;
            }
            if step == Step::Due {
                return OnCheck::Probe;
            }
            self.check = None;
            self.asking = true;
            OnCheck::Ask
        }

        /// The main frame's render process exited, and the hang with it. Says when it was
        /// killed here, if it was.
        pub(super) fn exited(&mut self) -> Option<Instant> {
            let killed = self.killed;
            self.over();
            killed
        }

        /// A page started loading in the webview. Says whether that is a queued reload coming
        /// true, which ends the hang and makes its notice due.
        pub(super) fn loaded(&mut self) -> bool {
            let reloaded = self.queued;
            if reloaded {
                self.over();
            }
            reloaded
        }
    }

    /// One WebView2 process, as far as picking the one to kill goes.
    #[derive(Debug)]
    pub(super) struct Proc {
        pub pid: u32,
        pub renderer: bool,
        /// The frames it renders, by id.
        pub frames: Vec<u32>,
    }

    /// The render process behind frame `frame`. 0 is what WebView2 gives for a frame it cannot
    /// name yet, so it names no process either.
    pub(super) fn renderer_of(frame: u32, procs: &[Proc]) -> Option<u32> {
        if frame == 0 {
            return None;
        }
        procs.iter().find(|p| p.renderer && p.frames.contains(&frame)).map(|p| p.pid)
    }

    // --- Recovery -------------------------------------------------------------------------------

    /// One watched window, by label rather than by webview: a mini player closed and opened
    /// again is the same window to the user, with the same one question on screen if one is. It
    /// holds no webview itself.
    struct Watch {
        app: AppHandle,
        label: String,
        /// Read and written on the main thread only. The mutex is for the answers and the
        /// timers, which cross other threads to get back there.
        hang: Mutex<Hang>,
    }

    impl Watch {
        fn hang(&self) -> MutexGuard<'_, Hang> {
            self.hang.lock().unwrap_or_else(|e| e.into_inner())
        }
    }

    thread_local! {
        /// Per window label, on the main thread, like the budgets.
        static WATCHES: RefCell<HashMap<String, Arc<Watch>>> = RefCell::new(HashMap::new());
    }

    /// Watches a main or mini window's WebView2 processes. Called once per webview, on the main
    /// thread, which is where WebView2 raises its events.
    pub fn watch(win: &tauri::WebviewWindow) {
        let (app, label) = (win.app_handle().clone(), win.label().to_owned());
        let res = win.with_webview(move |wv| {
            let w = WATCHES.with(|all| {
                let mut all = all.borrow_mut();
                let new = || Arc::new(Watch { app, label: label.clone(), hang: Mutex::default() });
                all.entry(label.clone()).or_insert_with(new).clone()
            });
            w.hang().new_webview();
            let (on_failed, on_loading) = (w.clone(), w.clone());
            let failing = ProcessFailedEventHandler::create(Box::new(move |webview, args| {
                if let (Some(webview), Some(args)) = (webview, args) {
                    failed(&on_failed, &webview, &args);
                }
                Ok(())
            }));
            let loading = ContentLoadingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    loading_started(&on_loading, &args);
                }
                Ok(())
            }));
            // Registered for the life of the webview, so the tokens are not kept.
            let mut token = 0;
            // SAFETY: the controller is live and this is its thread; `token` is a valid out
            // pointer for the calls.
            let watched = unsafe {
                wv.controller().CoreWebView2().map(|v| {
                    let failed = v.add_ProcessFailed(&failing, &mut token);
                    (failed, v.add_ContentLoading(&loading, &mut token))
                })
            };
            let unwatched = |event: &str, e: windows::core::Error| {
                tracing::warn!(
                    window = %w.label,
                    event,
                    error = %e,
                    "webhealth: could not watch the webview"
                )
            };
            match watched {
                Ok((failed, loaded)) => {
                    if let Err(e) = failed {
                        unwatched("ProcessFailed", e);
                    }
                    if let Err(e) = loaded {
                        unwatched("ContentLoading", e);
                    }
                }
                Err(e) => unwatched("CoreWebView2", e),
            }
        });
        if let Err(e) = res {
            tracing::warn!(error = %e, "webhealth: could not watch the webview");
        }
    }

    /// One `ProcessFailed` event. The browser, GPU and utility processes are shared, so every
    /// watched window gets, and logs, its own copy of theirs.
    fn failed(w: &Arc<Watch>, webview: &ICoreWebView2, args: &ICoreWebView2ProcessFailedEventArgs) {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: a live event argument and a valid out pointer, as in every block below.
        if let Err(e) = unsafe { args.ProcessFailedKind(&mut kind) } {
            tracing::warn!(window = %w.label, error = %e, "webview2: unreadable process failure");
            return;
        }
        let action = action_for(kind);
        // Nothing exited, so there is no reason or exit code to log.
        if action == Action::Hung {
            return unresponsive(w);
        }
        let (reason, exit_code, process) = details(args);
        tracing::warn!(
            window = %w.label,
            kind = %kind_label(kind),
            reason = %reason_label(reason),
            exit_code = %format_args!("{exit_code:#x}"),
            process = process.as_deref(),
            uptime_min = uptime_min(),
            "webview2: process failed"
        );
        match action {
            Action::Reload => exited(w, webview),
            Action::Dead => tracing::error!(
                window = %w.label,
                "webview2: the browser process is gone and the window with it, until Topify is \
                 started again"
            ),
            Action::Hung | Action::LogOnly => {}
        }
    }

    /// The reason, the exit code and, for a utility process, which one it was, from the event's
    /// second interface. A runtime too old to have it leaves them at their defaults.
    fn details(
        args: &ICoreWebView2ProcessFailedEventArgs,
    ) -> (COREWEBVIEW2_PROCESS_FAILED_REASON, i32, Option<String>) {
        let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON::default();
        let mut exit_code = 0;
        let mut process = PWSTR::null();
        if let Ok(args) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
            // SAFETY: see `failed`. A string WebView2 hands out is ours to free, which
            // `take_pwstr` does.
            unsafe {
                let _ = args.Reason(&mut reason);
                let _ = args.ExitCode(&mut exit_code);
                let _ = args.ProcessDescription(&mut process);
            }
        }
        (reason, exit_code, Some(take_pwstr(process)).filter(|p| !p.is_empty()))
    }

    /// The main frame's render process is gone, and WebView2 has put its error page in the window.
    /// Whatever hang there was went with it.
    fn exited(w: &Watch, webview: &ICoreWebView2) {
        let killed = w.hang().exited();
        match on_exit(killed, Instant::now(), recovery_enabled(), || budget_allows(&w.label)) {
            OnExit::Reload(reason) => reload(w, webview, reason),
            OnExit::Disabled => {
                tracing::warn!(window = %w.label, "webview2: TOPIFY_WEB_RECOVERY=0, not reloading")
            }
            // `budget_allows` said so.
            OnExit::OverBudget => {}
        }
    }

    /// A page started loading in the webview, which takes a render process that answers.
    fn loading_started(w: &Watch, args: &ICoreWebView2ContentLoadingEventArgs) {
        let mut error_page = BOOL::default();
        // SAFETY: a live event argument and a valid out pointer.
        let _ = unsafe { args.IsErrorPage(&mut error_page) };
        // WebView2's own page over a process that died says nothing of ours.
        if !error_page.as_bool() && w.hang().loaded() {
            landed(w);
        }
    }

    /// The main frame's render process has left input unanswered for 15 s. Like WebKit, Chromium
    /// only looks while it waits on input, so an untouched window does not trip this. Unlike a
    /// dead process, a hung one may still come back, and killing it throws away what the user had
    /// on screen: that is theirs to decide, so they are asked.
    fn unresponsive(w: &Arc<Watch>) {
        let enabled = recovery_enabled();
        let on = w.hang().unresponsive(enabled, Instant::now());
        if on.log {
            tracing::warn!(
                window = %w.label,
                uptime_min = uptime_min(),
                "webview2: render process stopped responding"
            );
            if !enabled {
                tracing::warn!(
                    window = %w.label,
                    "webview2: TOPIFY_WEB_RECOVERY=0, leaving it hung"
                );
            }
        }
        if on.ask {
            ask(w);
        }
    }

    /// Puts the question up. A native box, because the page it is about cannot draw one, and one
    /// that returns at once: `show` runs it on a thread of its own, so no message loop runs inside
    /// WebView2's callback, and it is given no owner window, since an owner on another thread
    /// would tie that thread's input to this one's. The answer hops back to the main thread.
    /// [`Hang`] sees to it that this is the window's only one on screen.
    fn ask(w: &Arc<Watch>) {
        tracing::info!(window = %w.label, "webview2: asking whether to reload the window");
        let answer = w.clone();
        w.app
            .dialog()
            .message(question(&w.label))
            .title("Topify")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(RELOAD.into(), KEEP_WAITING.into()))
            .show(move |reload| {
                let app = answer.app.clone();
                let _ = app.run_on_main_thread(move || answered(&answer, reload));
            });
    }

    /// The answer to the question on screen, on the main thread. Closing the box is "Keep
    /// waiting". The box may have outlived the hang it was put up for, and the window too, so the
    /// answer is taken for the window as it is now, and said in the log whatever comes of it.
    fn answered(w: &Arc<Watch>, reload: bool) {
        let now = Instant::now();
        let on = w.hang().answered(reload, now);
        let answer = if reload { RELOAD } else { KEEP_WAITING };
        let gone = w.app.get_webview_window(&w.label).is_none();
        match on {
            OnAnswer::Ignored => tracing::info!(
                window = %w.label,
                answer,
                "webview2: answer ignored, the page is responding again"
            ),
            _ if gone => {
                tracing::info!(
                    window = %w.label,
                    answer,
                    "webview2: answer dropped, the window is gone"
                )
            }
            OnAnswer::Kill => {
                tracing::info!(window = %w.label, answer, "webview2: the user answered");
                // Started here and not where the kill succeeds, so that it also finds a kill
                // that was never tried, or never heard of again.
                later(w, KILL_GRACE, move |w| kill_overdue(w, now));
                with_webview(w, kill_render_process);
            }
            OnAnswer::Wait(check) => {
                tracing::info!(window = %w.label, answer, "webview2: the user answered");
                check_later(w, check);
            }
        }
    }

    /// Hands `f` the webview of `w`'s window, on the main thread, if the window is still there.
    fn with_webview(w: &Arc<Watch>, f: impl FnOnce(&Arc<Watch>, &ICoreWebView2) + Send + 'static) {
        let Some(win) = w.app.get_webview_window(&w.label) else { return };
        let w = w.clone();
        let res = win.with_webview(move |wv| {
            // SAFETY: the controller is live and this is its thread.
            match unsafe { wv.controller().CoreWebView2() } {
                Ok(webview) => f(&w, &webview),
                Err(e) => {
                    tracing::warn!(window = %w.label, error = %e, "webview2: no webview to reach")
                }
            }
        });
        if let Err(e) = res {
            tracing::warn!(error = %e, "webview2: could not reach the webview");
        }
    }

    /// Runs `f` on the main thread once `delay` has passed. On a timer of its own, so nothing
    /// waits inside a WebView2 callback, and only ever started for a hang that is being answered
    /// or waited out.
    fn later(w: &Arc<Watch>, delay: Duration, f: impl FnOnce(&Arc<Watch>) + Send + 'static) {
        let w = w.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(delay).await;
            let app = w.app.clone();
            let _ = app.run_on_main_thread(move || f(&w));
        });
    }

    /// Checks on the window once [`ASK_AGAIN`] has passed. The event cannot be counted on to come
    /// again while a hang lasts: WebView2 Runtime 158 raised it once per hang, whatever was
    /// clicked afterwards, and again only for a process that had answered and hung anew. Without
    /// this, "Keep waiting" on a page that never comes back would be the last word. Only an
    /// answer to the question starts a check, so there is none with `TOPIFY_WEB_RECOVERY=0`.
    fn check_later(w: &Arc<Watch>, check: Check) {
        later(w, ASK_AGAIN, move |w| checked(w, check, Step::Due));
    }

    /// One step of `check`, on the main thread.
    fn checked(w: &Arc<Watch>, check: Check, step: Step) {
        let now = Instant::now();
        let on = w.hang().checked(check, step, now);
        // Since the hang's first event, not since the question or the check.
        let hung_secs = now.duration_since(check.hang).as_secs();
        match on {
            // A window that is gone has nothing left to check on.
            OnCheck::Probe => {
                with_webview(w, move |w, webview| probe(w, webview, check));
            }
            OnCheck::Ask => {
                tracing::warn!(
                    window = %w.label,
                    hung_secs,
                    "webview2: render process still not responding"
                );
                ask(w);
            }
            OnCheck::Over { reloaded } => {
                tracing::info!(
                    window = %w.label,
                    hung_secs,
                    "webview2: render process responding again"
                );
                if reloaded {
                    landed(w);
                }
            }
            OnCheck::Nothing => {}
        }
    }

    /// Sends the page a script to run, which it only does once its main thread is free: the
    /// answer ends the hang whenever it comes, and [`PROBE_WAIT`] without one asks again. A
    /// script that cannot even be sent is no answer either, and nothing else would ever ask.
    fn probe(w: &Arc<Watch>, webview: &ICoreWebView2, check: Check) {
        let watch = w.clone();
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |res, _| {
            // An error is a process that went away with the script still waiting in it.
            if res.is_ok() {
                checked(&watch, check, Step::Answered);
            }
            Ok(())
        }));
        // SAFETY: a live interface on its own thread.
        match unsafe { webview.ExecuteScript(w!("0"), &handler) } {
            Ok(()) => later(w, PROBE_WAIT, move |w| checked(w, check, Step::TimedOut)),
            Err(e) => {
                tracing::warn!(
                    window = %w.label,
                    error = %e,
                    "webview2: could not check on the page"
                );
                checked(w, check, Step::Unsent);
            }
        }
    }

    /// The id of `webview`'s main frame, or 0 from a runtime too old to say.
    fn frame_id(webview: &ICoreWebView2) -> u32 {
        let mut frame = 0;
        // SAFETY: a live interface on its own thread, and a valid out pointer.
        let _ = unsafe { webview.cast::<ICoreWebView2_20>().and_then(|v| v.FrameId(&mut frame)) };
        frame
    }

    /// Kills the render process behind `webview`'s main frame; `failed` gets the exit and reloads.
    /// WebView2 has no call for it, and a navigation would wait on the very process that does not
    /// answer, so the process is looked up by the frame it renders and ended the way Task Manager
    /// would.
    fn kill_render_process(w: &Arc<Watch>, webview: &ICoreWebView2) {
        if let Err(e) = find_and_kill(w, webview) {
            not_killed(w, webview, &e);
        }
    }

    fn find_and_kill(w: &Arc<Watch>, webview: &ICoreWebView2) -> windows::core::Result<()> {
        let frame = frame_id(webview);
        // SAFETY: live interfaces on their own thread.
        let env = unsafe {
            webview
                .cast::<ICoreWebView2_2>()?
                .Environment()?
                .cast::<ICoreWebView2Environment13>()?
        };
        let (w, webview) = (w.clone(), webview.clone());
        let handler =
            GetProcessExtendedInfosCompletedHandler::create(Box::new(move |res, infos| {
                let killed = res
                    .and_then(|()| infos.ok_or_else(|| E_POINTER.into()))
                    .and_then(|infos| processes(&infos))
                    .and_then(|procs| {
                        renderer_of(frame, &procs).ok_or_else(|| ERROR_NOT_FOUND.into())
                    })
                    .and_then(|pid| {
                        tracing::warn!(
                            window = %w.label,
                            pid,
                            "webview2: killing the render process to reload the page"
                        );
                        kill(pid)
                    });
                // A kill that worked is followed by the exit within milliseconds.
                if let Err(e) = killed {
                    not_killed(&w, &webview, &e);
                }
                Ok(())
            }));
        // SAFETY: as above.
        unsafe { env.GetProcessExtendedInfos(&handler) }
    }

    /// The kill did not happen: a runtime too old for the calls it takes, or a process that could
    /// not be found or opened. The user still asked for the page, so it is loaded over the process
    /// as it is, to land whenever that answers again, and the window is checked on like one the
    /// user chose to wait for.
    fn not_killed(w: &Arc<Watch>, webview: &ICoreWebView2, e: &windows::core::Error) {
        let check = w.hang().not_killed(Instant::now());
        tracing::warn!(
            window = %w.label,
            error = %e,
            "webview2: could not kill the render process"
        );
        queue_reload(w, webview);
        check_later(w, check);
    }

    /// [`KILL_GRACE`] after "Reload" was answered at `asked`. With no exit since and no failure
    /// heard of, the kill hit some other process, or the webview could not be reached to try it,
    /// or WebView2 never came back with its processes: all the same as a kill that failed.
    fn kill_overdue(w: &Arc<Watch>, asked: Instant) {
        let Some(check) = w.hang().kill_missed(asked, Instant::now()) else { return };
        tracing::warn!(
            window = %w.label,
            "webview2: the render process has not exited since its reload was asked for"
        );
        with_webview(w, queue_reload);
        check_later(w, check);
    }

    /// A snapshot of the app's WebView2 processes, for [`renderer_of`].
    fn processes(
        infos: &ICoreWebView2ProcessExtendedInfoCollection,
    ) -> windows::core::Result<Vec<Proc>> {
        let mut procs = Vec::new();
        // SAFETY: live interfaces on their own thread, and valid out pointers.
        unsafe {
            let mut count = 0;
            infos.Count(&mut count)?;
            for i in 0..count {
                let info = infos.GetValueAtIndex(i)?;
                let process = info.ProcessInfo()?;
                let (mut pid, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
                process.ProcessId(&mut pid)?;
                process.Kind(&mut kind)?;
                let renderer = kind == COREWEBVIEW2_PROCESS_KIND_RENDERER;
                // Only a render process has frames.
                let frames = if renderer { frames_of(&info)? } else { Vec::new() };
                procs.push(Proc { pid: pid as u32, renderer, frames });
            }
        }
        Ok(procs)
    }

    /// The ids of the frames a render process holds.
    fn frames_of(info: &ICoreWebView2ProcessExtendedInfo) -> windows::core::Result<Vec<u32>> {
        let mut frames = Vec::new();
        // SAFETY: as in `processes`.
        unsafe {
            // The collection is held for as long as its iterator is read: WebView2's iterator
            // does not keep it alive, and reading one whose collection had been released took the
            // whole app down.
            let Ok(collection) = info.AssociatedFrameInfos() else { return Ok(frames) };
            let iter = collection.GetIterator()?;
            let mut more = BOOL::default();
            iter.HasCurrent(&mut more)?;
            while more.as_bool() {
                let mut id = 0;
                iter.GetCurrent()?.cast::<ICoreWebView2FrameInfo2>()?.FrameId(&mut id)?;
                frames.push(id);
                iter.MoveNext(&mut more)?;
            }
        }
        Ok(frames)
    }

    fn kill(pid: u32) -> windows::core::Result<()> {
        // SAFETY: the handle is ours from `OpenProcess` to `CloseHandle`.
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, false, pid)?;
            // 1 is what Task Manager ends a process with, and what WebView2 reports as terminated.
            let res = TerminateProcess(process, 1);
            let _ = CloseHandle(process);
            res
        }
    }

    /// Loads the app root in a webview whose render process is gone. The notice goes into the
    /// slot first, so the reloaded page finds it on boot, then the load, then the event for a main
    /// window that is still alive (a mini player recovery).
    fn reload(w: &Watch, webview: &ICoreWebView2, reason: RecoveryReason) {
        let slot = w.app.try_state::<RecoverySlot>();
        if let Some(slot) = &slot {
            slot.put(WebRecovery { reason, window: w.label.clone() });
        }
        if w.label == "main" {
            hide_native_video(&w.app);
        }
        let Some(root) = load_root(w, webview) else {
            // Nothing was reloaded, so the next page to load has nothing to tell the user.
            if let Some(slot) = &slot {
                slot.take();
            }
            return;
        };
        let _ = w.app.emit_to("main", "web-recovered", ());
        tracing::info!(window = %w.label, ?reason, %root, "webview2: page reloaded");
    }

    /// Loads the app root over a render process that is still there and does not answer. That
    /// load only happens once the process answers again, if it ever does, so nothing says
    /// "reloaded" yet: [`landed`] does when it has come true, and only for a load that WebView2
    /// took.
    fn queue_reload(w: &Arc<Watch>, webview: &ICoreWebView2) {
        if let Some(root) = load_root(w, webview) {
            w.hang().reload_queued();
            tracing::warn!(
                window = %w.label,
                %root,
                "webview2: reload queued behind the render process, which does not answer"
            );
        }
    }

    /// A reload that was queued behind a hung process has come true: the notice, the event for
    /// the main window, and the line in the log.
    fn landed(w: &Watch) {
        let reason = RecoveryReason::Unresponsive;
        if let Some(slot) = w.app.try_state::<RecoverySlot>() {
            slot.put(WebRecovery { reason, window: w.label.clone() });
        }
        if w.label == "main" {
            hide_native_video(&w.app);
        }
        let _ = w.app.emit_to("main", "web-recovered", ());
        tracing::info!(window = %w.label, ?reason, "webview2: page reloaded");
    }

    /// Navigates `webview` to the root of the app it is showing, which is Home, and says where
    /// that is. `None`, with a line in the log, if there was nowhere to go or no going there.
    fn load_root(w: &Watch, webview: &ICoreWebView2) -> Option<String> {
        let mut uri = PWSTR::null();
        // SAFETY: see `failed` and `details`.
        let root =
            unsafe { webview.Source(&mut uri) }.ok().and_then(|()| app_root(&take_pwstr(uri)));
        let Some(root) = root else {
            tracing::warn!(window = %w.label, "webview2: no URI to reload the page with");
            return None;
        };
        // SAFETY: see `failed`.
        if let Err(e) = unsafe { webview.Navigate(&HSTRING::from(root.as_str())) } {
            tracing::warn!(
                window = %w.label,
                error = %e,
                %root,
                "webview2: could not reload the page"
            );
            return None;
        }
        Some(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taking_the_slot_empties_it_and_the_latest_wins() {
        let slot = RecoverySlot::default();
        assert_eq!(slot.take(), None);
        slot.put(WebRecovery { reason: RecoveryReason::Crashed, window: "mini".into() });
        slot.put(WebRecovery { reason: RecoveryReason::Unresponsive, window: "main".into() });
        assert_eq!(
            slot.take(),
            Some(WebRecovery { reason: RecoveryReason::Unresponsive, window: "main".into() })
        );
        assert_eq!(slot.take(), None);
    }

    #[test]
    fn recovery_serializes_the_way_the_page_reads_it() {
        let r = WebRecovery { reason: RecoveryReason::Crashed, window: "main".into() };
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"reason":"crashed","window":"main"}"#);
        let r = WebRecovery { reason: RecoveryReason::Unresponsive, window: "mini".into() };
        assert!(serde_json::to_string(&r).unwrap().contains(r#""reason":"unresponsive""#));
    }

    #[cfg(any(target_os = "linux", windows))]
    mod shared {
        use std::time::{Duration, Instant};

        use super::super::shared::*;

        #[test]
        fn budget_allows_three_reloads_in_ten_minutes() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let mut b = Budget::default();
            assert_eq!(b.take(at(0)), Take::Allowed);
            assert_eq!(b.take(at(60)), Take::Allowed);
            assert_eq!(b.take(at(120)), Take::Allowed);
            assert_eq!(b.take(at(180)), Take::Spent { first: true });
            assert_eq!(b.take(at(240)), Take::Spent { first: false });
            // The first reload ages out at 10 min, so one more fits, and the warning is re-armed.
            assert_eq!(b.take(at(600)), Take::Allowed);
            assert_eq!(b.take(at(601)), Take::Spent { first: true });
            assert_eq!(b.take(at(660)), Take::Allowed);
        }

        #[test]
        fn the_app_root_keeps_scheme_host_and_port() {
            assert_eq!(
                app_root("tauri://localhost/playlist/PLx?y=1").as_deref(),
                Some("tauri://localhost/")
            );
            assert_eq!(
                app_root("http://localhost:1420/library#top").as_deref(),
                Some("http://localhost:1420/")
            );
            assert_eq!(
                app_root("http://127.0.0.1:1420").as_deref(),
                Some("http://127.0.0.1:1420/")
            );
            assert_eq!(app_root("about:blank"), None);
        }
    }

    #[cfg(windows)]
    mod win {
        use std::time::{Duration, Instant};

        use webview2_com::Microsoft::Web::WebView2::Win32::*;

        use super::super::win::*;
        use super::super::RecoveryReason;

        #[test]
        fn only_the_pages_own_process_is_answered() {
            assert_eq!(
                action_for(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED),
                Action::Reload
            );
            assert_eq!(
                action_for(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE),
                Action::Hung
            );
            assert_eq!(
                action_for(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED),
                Action::Dead
            );
            // WebView2 starts these again by itself, and a subframe's renderer leaves the page up.
            for kind in [
                COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
                COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED,
                COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED,
                COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
                COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_PLUGIN_PROCESS_EXITED,
                COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_BROKER_PROCESS_EXITED,
                COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED,
                // A kind from a runtime newer than these bindings.
                COREWEBVIEW2_PROCESS_FAILED_KIND(99),
            ] {
                assert_eq!(action_for(kind), Action::LogOnly, "{kind:?}");
            }
        }

        #[test]
        fn kinds_and_reasons_are_named_in_the_log() {
            let kind = |k| kind_label(k).into_owned();
            assert_eq!(
                kind(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED),
                "render-exited"
            );
            assert_eq!(
                kind(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE),
                "render-unresponsive"
            );
            assert_eq!(
                kind(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED),
                "browser-exited"
            );
            assert_eq!(kind(COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED), "gpu-exited");
            assert_eq!(
                kind(COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED),
                "utility-exited"
            );
            assert_eq!(
                kind(COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED),
                "frame-render-exited"
            );
            assert_eq!(kind(COREWEBVIEW2_PROCESS_FAILED_KIND(99)), "other(99)");

            let reason = |r| reason_label(r).into_owned();
            assert_eq!(reason(COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED), "unexpected");
            assert_eq!(reason(COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED), "crashed");
            assert_eq!(reason(COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED), "terminated");
            assert_eq!(reason(COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY), "out-of-memory");
            assert_eq!(reason(COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED), "launch-failed");
            // The reasons newer runtimes have and these bindings do not keep their number.
            assert_eq!(reason(COREWEBVIEW2_PROCESS_FAILED_REASON(8)), "other(8)");
        }

        /// A budget that must not be asked.
        fn untouched() -> bool {
            panic!("the budget was asked")
        }

        #[test]
        fn a_crash_reloads_within_the_budget_and_not_past_it() {
            let now = Instant::now();
            assert_eq!(on_exit(None, now, true, || true), OnExit::Reload(RecoveryReason::Crashed));
            assert_eq!(on_exit(None, now, true, || false), OnExit::OverBudget);
        }

        #[test]
        fn the_exit_after_a_reload_the_user_chose_does_not_ask_the_budget() {
            let killed = Instant::now();
            let now = killed + Duration::from_millis(5);
            assert_eq!(
                on_exit(Some(killed), now, true, untouched),
                OnExit::Reload(RecoveryReason::Unresponsive)
            );
        }

        #[test]
        fn nothing_reloads_with_the_switch_off() {
            assert_eq!(on_exit(None, Instant::now(), false, untouched), OnExit::Disabled);
        }

        #[test]
        fn a_kill_that_never_landed_does_not_claim_a_later_crash() {
            let killed = Instant::now();
            let at = |s: u64| killed + Duration::from_secs(s);
            assert_eq!(
                on_exit(Some(killed), at(29), true, untouched),
                OnExit::Reload(RecoveryReason::Unresponsive)
            );
            // Half a minute on, the process dying is a crash of its own, under the budget.
            assert_eq!(
                on_exit(Some(killed), at(30), true, || true),
                OnExit::Reload(RecoveryReason::Crashed)
            );
            assert_eq!(on_exit(Some(killed), at(300), true, || false), OnExit::OverBudget);
        }

        const QUIET: OnHang = OnHang { log: false, ask: false };
        const LOGGED: OnHang = OnHang { log: true, ask: false };
        const ASKED: OnHang = OnHang { log: true, ask: true };

        #[test]
        fn the_first_event_of_a_hang_is_logged_and_asked_about() {
            let now = Instant::now();
            assert_eq!(on_unresponsive(true, false, false, None, None, now), ASKED);
        }

        #[test]
        fn no_second_question_goes_up_beside_the_one_on_screen() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            assert_eq!(on_unresponsive(true, true, false, None, Some(at(0)), at(3)), QUIET);
            // Ten quiet seconds on it is logged again, and still not asked about twice.
            for s in [15, 120] {
                assert_eq!(
                    on_unresponsive(true, true, false, None, Some(at(0)), at(s)),
                    LOGGED,
                    "{s} s"
                );
            }
        }

        #[test]
        fn a_process_being_killed_is_past_logging_and_asking() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            for s in [3, 15] {
                assert_eq!(on_unresponsive(true, false, true, None, Some(at(0)), at(s)), QUIET);
            }
        }

        #[test]
        fn keep_waiting_holds_the_question_back_for_its_half_minute() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            // "Keep waiting" at 20 s, so no question before 50 s. The event comes every 5 s.
            let until = Some(at(50));
            assert_eq!(on_unresponsive(true, false, false, until, Some(at(20)), at(25)), QUIET);
            assert_eq!(on_unresponsive(true, false, false, until, Some(at(45)), at(49)), QUIET);
            assert_eq!(
                on_unresponsive(true, false, false, until, Some(at(45)), at(50)),
                OnHang { log: false, ask: true }
            );
        }

        #[test]
        fn the_event_is_logged_again_after_ten_quiet_seconds() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let until = Some(at(60));
            assert_eq!(on_unresponsive(true, false, false, until, Some(at(0)), at(9)), QUIET);
            // Logged, and "Keep waiting" still holds its question back.
            assert_eq!(on_unresponsive(true, false, false, until, Some(at(0)), at(10)), LOGGED);
            assert_eq!(on_unresponsive(true, false, false, until, Some(at(0)), at(75)), ASKED);
        }

        #[test]
        fn the_switch_off_logs_and_never_asks() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            assert_eq!(on_unresponsive(false, false, false, None, None, at(0)), LOGGED);
            assert_eq!(on_unresponsive(false, false, false, None, Some(at(0)), at(5)), QUIET);
            assert_eq!(on_unresponsive(false, false, false, None, Some(at(5)), at(40)), LOGGED);
        }

        /// A window that hung at 0 s, with its question on screen.
        fn asked(at: impl Fn(u64) -> Instant) -> Hang {
            let mut hang = Hang::default();
            assert_eq!(hang.unresponsive(true, at(0)), ASKED);
            hang
        }

        /// The same, answered "Keep waiting" at 2 s: the check that is due at 32 s.
        fn waiting(at: impl Fn(u64) -> Instant) -> (Hang, Check) {
            let mut hang = asked(&at);
            let OnAnswer::Wait(check) = hang.answered(false, at(2)) else {
                panic!("keep waiting did not start a check")
            };
            (hang, check)
        }

        #[test]
        fn a_window_waited_for_is_checked_on_and_asked_about_again_if_it_stays_hung() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let (mut hang, check) = waiting(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(hang.checked(check, Step::TimedOut, at(37)), OnCheck::Ask);
            assert_eq!(hang.answered(true, at(40)), OnAnswer::Kill);
        }

        #[test]
        fn a_window_that_answers_its_check_is_left_alone() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let (mut hang, check) = waiting(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(
                hang.checked(check, Step::Answered, at(32)),
                OnCheck::Over { reloaded: false }
            );
            // The probe's own timeout finds nothing left to do, and the next hang starts afresh.
            assert_eq!(hang.checked(check, Step::TimedOut, at(37)), OnCheck::Nothing);
            assert_eq!(hang.unresponsive(true, at(100)), ASKED);
        }

        #[test]
        fn a_probe_that_could_not_be_sent_asks_again_at_once() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let (mut hang, check) = waiting(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(hang.checked(check, Step::Unsent, at(32)), OnCheck::Ask);
        }

        #[test]
        fn a_probe_answered_late_ends_the_hang_with_the_question_up_again() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let (mut hang, check) = waiting(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(hang.checked(check, Step::TimedOut, at(37)), OnCheck::Ask);
            assert_eq!(
                hang.checked(check, Step::Answered, at(45)),
                OnCheck::Over { reloaded: false }
            );
            // The question is still on screen, and its answer finds a page that is fine.
            assert_eq!(hang.answered(true, at(50)), OnAnswer::Ignored);
        }

        #[test]
        fn a_check_stands_back_for_a_question_a_kill_or_a_later_check() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);

            // An event put the question up while the probe was out.
            let (mut hang, check) = waiting(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(hang.unresponsive(true, at(33)), ASKED);
            assert_eq!(hang.checked(check, Step::TimedOut, at(37)), OnCheck::Nothing);
            // Its answer is being carried out: the exit ends the hang, not a probe the process
            // still answered on its way out, or the exit would not find the kill it follows.
            assert_eq!(hang.answered(true, at(38)), OnAnswer::Kill);
            assert_eq!(hang.checked(check, Step::Answered, at(38)), OnCheck::Nothing);
            assert_eq!(hang.exited(), Some(at(38)));

            // A later check took its place.
            let (mut hang, first) = waiting(at);
            assert_eq!(hang.checked(first, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(hang.checked(first, Step::TimedOut, at(37)), OnCheck::Ask);
            let OnAnswer::Wait(second) = hang.answered(false, at(38)) else { panic!() };
            assert_eq!(hang.checked(first, Step::TimedOut, at(39)), OnCheck::Nothing);
            assert_eq!(hang.checked(second, Step::Due, at(68)), OnCheck::Probe);
            // The first one's script running at last still says the page is back.
            assert_eq!(
                hang.checked(first, Step::Answered, at(69)),
                OnCheck::Over { reloaded: false }
            );
        }

        #[test]
        fn a_check_from_a_hang_that_is_over_does_nothing() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let ends: [fn(&mut Hang); 2] = [
                |hang| {
                    hang.exited();
                },
                |hang| hang.new_webview(),
            ];
            for end in ends {
                let (mut hang, check) = waiting(at);
                end(&mut hang);
                for step in [Step::Due, Step::Answered, Step::TimedOut, Step::Unsent] {
                    assert_eq!(hang.checked(check, step, at(32)), OnCheck::Nothing, "{step:?}");
                }
            }
        }

        #[test]
        fn one_question_is_on_screen_at_a_time_and_its_answer_is_for_the_window_as_it_is() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);

            // The process died under the question: the page was reloaded, so there is nothing
            // to reload or to wait for.
            let mut hang = asked(at);
            assert_eq!(hang.exited(), None);
            assert_eq!(hang.answered(true, at(20)), OnAnswer::Ignored);
            let mut hang = asked(at);
            hang.exited();
            assert_eq!(hang.answered(false, at(20)), OnAnswer::Ignored);

            // It hung again under that same question: no second one goes up, and the one on
            // screen is answered for the hang going on.
            let mut hang = asked(at);
            hang.exited();
            assert_eq!(hang.unresponsive(true, at(60)), LOGGED);
            assert_eq!(hang.answered(true, at(70)), OnAnswer::Kill);
            let mut hang = asked(at);
            hang.exited();
            assert_eq!(hang.unresponsive(true, at(60)), LOGGED);
            assert!(matches!(hang.answered(false, at(70)), OnAnswer::Wait(_)));

            // Once it is answered, the next hang gets a question of its own.
            let mut hang = asked(at);
            hang.exited();
            assert_eq!(hang.answered(true, at(20)), OnAnswer::Ignored);
            assert_eq!(hang.unresponsive(true, at(60)), ASKED);
        }

        #[test]
        fn a_webview_built_again_keeps_the_question_that_is_on_screen() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            let mut hang = asked(at);
            hang.new_webview();
            assert_eq!(hang.unresponsive(true, at(60)), LOGGED);
            assert_eq!(hang.answered(true, at(70)), OnAnswer::Kill);
        }

        #[test]
        fn a_kill_that_no_exit_follows_falls_back_to_loading_the_page() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);

            let mut hang = asked(at);
            assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
            let check = hang.kill_missed(at(1), at(31)).expect("the kill missed");
            // The page is loaded over the process and checked on like one that is waited for.
            assert_eq!(hang.checked(check, Step::Due, at(61)), OnCheck::Probe);
            assert_eq!(hang.checked(check, Step::TimedOut, at(66)), OnCheck::Ask);

            // The exit came: nothing to fall back from.
            let mut hang = asked(at);
            assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
            assert_eq!(hang.exited(), Some(at(1)));
            assert_eq!(hang.kill_missed(at(1), at(31)), None);

            // The kill failed outright, and was fallen back from then: the grace that runs out
            // after every "Reload" finds nothing more to do.
            let mut hang = asked(at);
            assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
            hang.not_killed(at(2));
            assert_eq!(hang.kill_missed(at(1), at(31)), None);

            // Nor for a kill that has been followed by another since.
            let mut hang = asked(at);
            assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
            hang.not_killed(at(2));
            assert_eq!(hang.unresponsive(true, at(40)), ASKED);
            assert_eq!(hang.answered(true, at(41)), OnAnswer::Kill);
            assert_eq!(hang.kill_missed(at(1), at(42)), None);
        }

        #[test]
        fn a_reload_that_never_reached_the_webview_falls_back_when_its_grace_runs_out() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            // "Reload", and then nothing: no kill, no failure, no exit.
            let mut hang = asked(at);
            assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
            let check = hang.kill_missed(at(1), at(31)).expect("nothing came of the reload");
            // No load was queued either, so none is owed a notice.
            assert!(!hang.loaded());
            // The window is checked on, and asked about again.
            assert_eq!(hang.checked(check, Step::Due, at(61)), OnCheck::Probe);
            assert_eq!(hang.checked(check, Step::TimedOut, at(66)), OnCheck::Ask);
        }

        #[test]
        fn a_load_that_could_not_be_queued_owes_no_notice() {
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);
            // The kill failed, and so did loading the page over the process.
            let mut hang = asked(at);
            assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
            let check = hang.not_killed(at(2));
            // A page the user loads some other way is not that reload coming true.
            assert!(!hang.loaded());
            // Nor is the page answering its check: it was never reloaded.
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(
                hang.checked(check, Step::Answered, at(32)),
                OnCheck::Over { reloaded: false }
            );
        }

        #[test]
        fn a_reload_that_is_only_queued_owes_its_notice_until_the_page_is_back() {
            /// The kill failed at 2 s and the reload was queued behind the hung process.
            fn queued(at: impl Fn(u64) -> Instant) -> (Hang, Check) {
                let mut hang = asked(&at);
                assert_eq!(hang.answered(true, at(1)), OnAnswer::Kill);
                let check = hang.not_killed(at(2));
                hang.reload_queued();
                (hang, check)
            }
            let t0 = Instant::now();
            let at = |s: u64| t0 + Duration::from_secs(s);

            // Nothing is owed for a load while no reload is queued.
            assert!(!asked(at).loaded());

            // The queued load starts: the page is back, and that is the moment to say so, once.
            let (mut hang, check) = queued(at);
            assert!(hang.loaded());
            assert!(!hang.loaded());
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Nothing);

            // Or its check finds the page answering first.
            let (mut hang, check) = queued(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(
                hang.checked(check, Step::Answered, at(32)),
                OnCheck::Over { reloaded: true }
            );
            assert!(!hang.loaded());

            // It never comes back and is asked about again; the notice is still owed.
            let (mut hang, check) = queued(at);
            assert_eq!(hang.checked(check, Step::Due, at(32)), OnCheck::Probe);
            assert_eq!(hang.checked(check, Step::TimedOut, at(37)), OnCheck::Ask);
            assert!(matches!(hang.answered(false, at(38)), OnAnswer::Wait(_)));
            assert!(hang.loaded());

            // The process dies instead: the exit's own reload carries the notice.
            let (mut hang, _) = queued(at);
            hang.exited();
            assert!(!hang.loaded());
        }

        #[test]
        fn the_question_names_the_window_it_is_about() {
            assert_eq!(
                question("main"),
                "Topify's window is not responding. Your music keeps playing."
            );
            assert_eq!(
                question("mini"),
                "Topify's mini player is not responding. Your music keeps playing."
            );
        }

        #[test]
        fn only_the_renderer_of_the_frame_is_picked() {
            let procs = [
                // The browser process: whatever it lists, it is never the one to kill.
                Proc { pid: 10, renderer: false, frames: vec![7] },
                Proc { pid: 11, renderer: true, frames: vec![3, 4] },
                Proc { pid: 12, renderer: true, frames: vec![7, 9] },
            ];
            assert_eq!(renderer_of(7, &procs), Some(12));
            assert_eq!(renderer_of(4, &procs), Some(11));
            assert_eq!(renderer_of(5, &procs), None);
            assert_eq!(renderer_of(7, &[]), None);
            // 0 is the frame WebView2 could not name, and matches nothing.
            let unnamed = [Proc { pid: 13, renderer: true, frames: vec![0] }];
            assert_eq!(renderer_of(0, &unnamed), None);
        }
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use std::collections::HashMap;

        use super::super::linux::*;

        #[test]
        fn stat_parses_after_the_last_paren() {
            let text = "4242 (Web (Content) )) x) S 4100 4242 4100 0 -1 4194560 1 2 3 4 \
                        1500 334 0 0 20 0 31 0 900 1000 2000 \n";
            let s = parse_stat(text).unwrap();
            assert_eq!(s.comm, "Web (Content) )) x");
            assert_eq!(s.ppid, 4100);
            assert_eq!(s.cpu_ticks, 1834);

            let plain = "77 (WebKitWebProces) S 70 77 70 0 -1 0 0 0 0 0 250 50 0 0 20 0 9 0 1 2 3";
            let s = parse_stat(plain).unwrap();
            assert_eq!((s.comm.as_str(), s.ppid, s.cpu_ticks), ("WebKitWebProces", 70, 300));

            assert_eq!(parse_stat("12 (cut short) S 1"), None);
            assert_eq!(parse_stat("garbage"), None);
        }

        #[test]
        fn status_reads_rss_and_threads() {
            let text = "Name:\tWebKitWebProces\nState:\tS (sleeping)\nVmRSS:\t  831488 kB\n\
                        RssAnon:\t 500000 kB\nThreads:\t31\n";
            assert_eq!(parse_status(text), Status { rss_kb: 831_488, threads: 31 });
            // A zombie: no VmRSS.
            assert_eq!(parse_status("Name:\tx\nThreads:\t1\n"), Status { rss_kb: 0, threads: 1 });
        }

        #[test]
        fn kinds_come_from_the_cut_short_comm() {
            assert_eq!(kind_label("WebKitWebProces"), "web");
            assert_eq!(kind_label("WebKitNetworkPr"), "net");
            assert_eq!(kind_label("WebKitGPUProces"), "gpu");
            assert_eq!(kind_label("WebKitSomething"), "other");
        }

        #[test]
        fn fd_kinds_drop_numbers_and_inodes() {
            assert_eq!(fd_kind("socket:[4711]"), "socket:");
            assert_eq!(fd_kind("pipe:[99]"), "pipe:");
            assert_eq!(fd_kind("anon_inode:sync_file"), "anon_inode:sync_file");
            assert_eq!(fd_kind("/dev/dri/renderD128"), "/dev/dri/renderD");
            assert_eq!(fd_kind("anon_inode:[eventfd]"), "anon_inode:[eventfd]");

            let mut targets = vec!["anon_inode:sync_file"; 5];
            targets.extend(["socket:[1]", "socket:[2]", "/dev/dri/renderD128", "pipe:[3]"]);
            targets.extend(["pipe:[4]", "pipe:[5]"]);
            assert_eq!(top_fd_kinds(targets, 3), "anon_inode:sync_file:5,pipe::3,socket::2");
        }

        #[test]
        fn descendants_are_found_within_four_hops() {
            // me=100 -> bwrap 200 -> bwrap 201 -> web 300; elsewhere: 1 -> 50 -> 400.
            let parents = HashMap::from([
                (200, 100),
                (201, 200),
                (300, 201),
                (301, 300),
                (302, 301),
                (400, 50),
                (50, 1),
                (100, 1),
            ]);
            assert!(descends_from(200, 100, &parents));
            assert!(descends_from(300, 100, &parents));
            assert!(descends_from(301, 100, &parents)); // four hops
            assert!(!descends_from(302, 100, &parents)); // five
            assert!(!descends_from(400, 100, &parents));
            assert!(!descends_from(999, 100, &parents));
        }

        #[test]
        fn health_line_groups_by_kind_biggest_first() {
            let p = |kind, pid, rss_kb, fd_kinds: Option<&str>| WebProc {
                kind,
                pid,
                rss_kb,
                fds: 10,
                threads: 3,
                cpu_s: 7,
                fd_kinds: fd_kinds.map(Into::into),
            };
            let line = health_line(
                135,
                301 * 1024,
                92,
                vec![
                    p("net", 5, 40 * 1024, None),
                    p("web", 6, 90 * 1024, None),
                    p("web", 7, 812 * 1024, Some("anon_inode:sync_file:4631")),
                ],
            );
            assert_eq!(
                line,
                "webhealth uptime_min=135 app_rss_mb=301 app_fds=92 webkit=[\
                 web 7 rss_mb=812 fds=10 thr=3 cpu_s=7 fd_kinds=anon_inode:sync_file:4631; \
                 web 6 rss_mb=90 fds=10 thr=3 cpu_s=7; net 5 rss_mb=40 fds=10 thr=3 cpu_s=7]"
            );
            assert!(health_line(0, 0, 0, vec![]).ends_with("webkit=[]"));
        }
    }
}
