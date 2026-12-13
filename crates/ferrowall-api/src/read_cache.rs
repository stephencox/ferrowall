//! The server's read cache: the answers of slow reads (configd's, or JSON rendered from them)
//! kept as text, so a page polling a status, or opened again, doesn't wait for configd.
//!
//! What it guarantees:
//! - a value computed `max_age` (5 s) ago or longer is never served: a change made outside
//!   ferrowall shows within 5 s, however slow or failed a refresh is;
//! - a failed answer is never kept: the next read asks again;
//! - every request that isn't a read (`is_read_request`) empties it, before it is routed and
//!   again once it is answered, and an answer computed while one was sent is not kept, so the
//!   next read after a save or action shows its effect;
//! - it holds no more than the last `max_age`'s keys: each value kept first drops every
//!   entry too old to be served (one still being refreshed in the background stays until its
//!   refresh ends).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ferrowall_model::Error;

/// What the cache reads the time from: `Instant::now` when installed, a fake one in tests.
pub type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

/// How long the installed cache serves a value: the longest a change made outside ferrowall
/// may take to show.
const MAX_AGE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct ReadCache {
    inner: Arc<Inner>,
}

struct Inner {
    max_age: Duration,
    clock: Clock,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Counts `forget_all` calls: an answer whose run started under an older generation may
    /// predate a write, and is not kept.
    generation: u64,
    entries: HashMap<String, Entry>,
}

struct Entry {
    value: String,
    /// When the run that computed `value` started: its age counts from there.
    at: Instant,
    /// Whether a background refresh of this key is under way.
    refreshing: bool,
}

impl std::fmt::Debug for ReadCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadCache")
            .field("max_age", &self.inner.max_age)
            .finish_non_exhaustive()
    }
}

impl ReadCache {
    pub fn new(max_age: Duration, clock: Clock) -> ReadCache {
        ReadCache {
            inner: Arc::new(Inner {
                max_age,
                clock,
                state: Mutex::new(State::default()),
            }),
        }
    }

    /// The server's cache: 5 s, on the system's clock.
    pub fn installed() -> ReadCache {
        ReadCache::new(MAX_AGE, Arc::new(Instant::now))
    }

    /// The value kept for `key` if it was computed less than `max_age` ago; otherwise `run`'s
    /// answer, kept when it is `Ok` and no `forget_all` came while it ran. A value past half
    /// its age is served and refreshed in the background, at most one refresh per key at a
    /// time (only where a tokio runtime runs; elsewhere it ages out and is run again).
    pub fn get_or_run(
        &self,
        key: &str,
        run: impl Fn() -> Result<String, Error> + Send + Sync + 'static,
    ) -> Result<String, Error> {
        let now = (self.inner.clock)();
        let mut state = self.inner.lock();
        let generation = state.generation;
        if let Some(entry) = state.entries.get_mut(key) {
            let age = now.saturating_duration_since(entry.at);
            if age < self.inner.max_age {
                let value = entry.value.clone();
                if age >= self.inner.max_age / 2 && !entry.refreshing {
                    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                        entry.refreshing = true;
                        drop(state);
                        self.refresh(&runtime, key, run, generation);
                    }
                }
                return Ok(value);
            }
        }
        drop(state);
        let value = run()?;
        self.inner.keep(key, &value, now, generation);
        Ok(value)
    }

    /// Empties every entry and stops the runs under way from keeping their answers.
    pub fn forget_all(&self) {
        let mut state = self.inner.lock();
        state.generation += 1;
        state.entries.clear();
    }

    fn refresh(
        &self,
        runtime: &tokio::runtime::Handle,
        key: &str,
        run: impl Fn() -> Result<String, Error> + Send + 'static,
        generation: u64,
    ) {
        let refresh = Refresh {
            inner: Arc::clone(&self.inner),
            key: key.to_string(),
            generation,
        };
        runtime.spawn_blocking(move || {
            let at = (refresh.inner.clock)();
            if let Ok(value) = run() {
                refresh.inner.keep(&refresh.key, &value, at, generation);
            }
        });
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps `value`, computed from `at`, unless a `forget_all` came since `generation` or a
    /// newer value is kept. Every entry `max_age` old or older leaves first (none would be
    /// served again), so keys asked once (a log page's search, a phrase) don't pile up while
    /// no write empties the cache; one whose background refresh still runs stays until that
    /// refresh ends, so the refresh clears its mark on the entry it set it on.
    fn keep(&self, key: &str, value: &str, at: Instant, generation: u64) {
        let now = (self.clock)();
        let mut state = self.lock();
        let max_age = self.max_age;
        state.entries.retain(|_, entry| {
            entry.refreshing || now.saturating_duration_since(entry.at) < max_age
        });
        if state.generation != generation {
            return;
        }
        match state.entries.get_mut(key) {
            Some(entry) if entry.at > at => {}
            Some(entry) => {
                entry.value = value.to_string();
                entry.at = at;
            }
            None => {
                state.entries.insert(
                    key.to_string(),
                    Entry {
                        value: value.to_string(),
                        at,
                        refreshing: false,
                    },
                );
            }
        }
    }
}

/// A background refresh under way: once it ends, however it ends (a panicking `run`
/// included), its key may be refreshed again.
struct Refresh {
    inner: Arc<Inner>,
    key: String,
    generation: u64,
}

impl Drop for Refresh {
    fn drop(&mut self) {
        let mut state = self.inner.lock();
        // After a `forget_all`, the key's entry (if any) is a new one, with its own refresh.
        if state.generation == self.generation {
            if let Some(entry) = state.entries.get_mut(&self.key) {
                entry.refreshing = false;
            }
        }
    }
}

/// The POSTs that only read besides the searches, from `ui/src/readPosts.json`, the list the
/// UI and the parity tool read: exact paths, `*` one segment of any name.
static READ_POSTS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let list: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("../../../ui/src/readPosts.json"))
            .expect("readPosts.json is a JSON object");
    list.into_iter().map(|(path, _)| path).collect()
});

/// Whether `path` is `pattern`, segment by segment, `*` matching any one segment.
fn matches(pattern: &str, path: &str) -> bool {
    pattern.split('/').count() == path.split('/').count()
        && pattern
            .split('/')
            .zip(path.split('/'))
            .all(|(want, have)| want == "*" || want == have)
}

/// Whether a request only reads, as `isReadRequest` (`tools/parity/src/reads.js`) has it: a
/// GET or HEAD, a POST to a search endpoint (a last segment starting `search`), or a POST to
/// one of `READ_POSTS`; any `.php` POST is not a read. A legacy page may also act through a
/// link (`firewall_schedule.php?act=del&id=0`), so a `.php` GET or HEAD whose query has `act`
/// is not a read either. `path` is the request's path with its query.
pub fn is_read_request(method: &hyper::Method, path: &str) -> bool {
    let (bare, query) = path.split_once('?').unwrap_or((path, ""));
    let bare = bare.trim_end_matches('/');
    let legacy = bare.ends_with(".php");
    if method == hyper::Method::GET || method == hyper::Method::HEAD {
        // `$_GET['act']`, as the legacy pages read it.
        return !(legacy && crate::mvc::request::parse_input(query).get("act").is_some());
    }
    if method != hyper::Method::POST || legacy {
        return false;
    }
    if bare.rsplit('/').next().unwrap_or("").starts_with("search") {
        return true;
    }
    READ_POSTS.iter().any(|pattern| matches(pattern, bare))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::mpsc;

    const MAX_AGE: Duration = Duration::from_secs(5);

    /// A clock that stands still until `set` moves it, in milliseconds from its start.
    struct FakeClock {
        millis: Arc<AtomicU64>,
    }

    impl FakeClock {
        fn cache() -> (FakeClock, ReadCache) {
            let start = Instant::now();
            let millis = Arc::new(AtomicU64::new(0));
            let read = Arc::clone(&millis);
            let clock: Clock =
                Arc::new(move || start + Duration::from_millis(read.load(Ordering::SeqCst)));
            (FakeClock { millis }, ReadCache::new(MAX_AGE, clock))
        }

        fn set(&self, millis: u64) {
            self.millis.store(millis, Ordering::SeqCst);
        }
    }

    /// A `run` that answers `v<n>` on its n-th call (from 0), and counts its calls.
    fn counting() -> (
        Arc<AtomicUsize>,
        impl Fn() -> Result<String, Error> + Send + Sync + Clone + 'static,
    ) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let run = move || Ok(format!("v{}", counter.fetch_add(1, Ordering::SeqCst)));
        (calls, run)
    }

    /// A `run` whose call number `held` (from 0) says it started and then waits to be let go;
    /// every other call answers at once. Answers `v<n>`.
    struct Held {
        calls: Arc<AtomicUsize>,
        started: mpsc::Receiver<()>,
        release: mpsc::Sender<()>,
    }

    fn held(
        held: usize,
    ) -> (
        Held,
        impl Fn() -> Result<String, Error> + Send + Sync + Clone + 'static,
    ) {
        let calls = Arc::new(AtomicUsize::new(0));
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel::<()>();
        let started_tx = Arc::new(Mutex::new(started_tx));
        let release_rx = Arc::new(Mutex::new(release_rx));
        let counter = Arc::clone(&calls);
        let run = move || {
            let call = counter.fetch_add(1, Ordering::SeqCst);
            if call == held {
                let _ = started_tx.lock().unwrap().send(());
                let _ = release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10));
            }
            Ok(format!("v{call}"))
        };
        (
            Held {
                calls,
                started,
                release,
            },
            run,
        )
    }

    impl Held {
        fn wait_started(&self) {
            self.started
                .recv_timeout(Duration::from_secs(10))
                .expect("the background refresh started");
        }
    }

    /// Waits until no background refresh holds the cache: each holds a clone of `inner`
    /// until it has kept (or dropped) its answer.
    async fn refreshes_done(cache: &ReadCache) {
        for _ in 0..1000 {
            if Arc::strong_count(&cache.inner) == 1 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("a background refresh did not finish");
    }

    #[test]
    fn a_value_is_kept_for_less_than_max_age() {
        let (clock, cache) = FakeClock::cache();
        let (calls, run) = counting();
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        clock.set(1000);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v0");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn each_key_keeps_its_own_value() {
        let (_clock, cache) = FakeClock::cache();
        let (calls, run) = counting();
        assert_eq!(cache.get_or_run("a", run.clone()).unwrap(), "v0");
        assert_eq!(cache.get_or_run("b", run.clone()).unwrap(), "v1");
        assert_eq!(cache.get_or_run("a", run).unwrap(), "v0");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_value_is_never_older_than_max_age() {
        let (clock, cache) = FakeClock::cache();
        let (calls, run) = counting();
        cache.get_or_run("k", run.clone()).unwrap();
        clock.set(4900);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        clock.set(5000);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v1");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_refresh_never_lets_an_aged_value_through() {
        let (clock, cache) = FakeClock::cache();
        let (held, run) = held(1);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        clock.set(3000);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        held.wait_started();
        clock.set(5100);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v2");
        held.release.send(()).unwrap();
        refreshes_done(&cache).await;
        // The refresh's answer, computed at 3 s, does not replace the one computed at 5.1 s.
        clock.set(5200);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v2");
        assert_eq!(held.calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_value_past_half_its_age_is_refreshed_once_in_the_background() {
        let (clock, cache) = FakeClock::cache();
        let (held, run) = held(1);
        cache.get_or_run("k", run.clone()).unwrap();
        clock.set(2400);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        assert_eq!(held.calls.load(Ordering::SeqCst), 1);
        clock.set(3000);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        held.wait_started();
        clock.set(3100);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        held.release.send(()).unwrap();
        refreshes_done(&cache).await;
        assert_eq!(held.calls.load(Ordering::SeqCst), 2);
        // Kept from 3 s: still served at 5.4 s, past the first value's 5 s and short of half
        // its own age, so no further refresh starts.
        clock.set(5400);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v1");
        assert_eq!(held.calls.load(Ordering::SeqCst), 2);
    }

    /// The keys a cache holds, in any order.
    fn keys(cache: &ReadCache) -> Vec<String> {
        let mut keys: Vec<String> = cache.inner.lock().entries.keys().cloned().collect();
        keys.sort();
        keys
    }

    #[test]
    fn an_aged_value_leaves_the_cache_when_another_is_kept() {
        let (clock, cache) = FakeClock::cache();
        let (_calls, run) = counting();
        for key in 0..100 {
            cache.get_or_run(&format!("k{key}"), run.clone()).unwrap();
        }
        assert_eq!(keys(&cache).len(), 100);
        clock.set(5000);
        cache.get_or_run("last", run).unwrap();
        assert_eq!(keys(&cache), ["last"]);
    }

    #[test]
    fn a_value_younger_than_max_age_stays_when_another_is_kept() {
        let (clock, cache) = FakeClock::cache();
        let (_calls, run) = counting();
        cache.get_or_run("old", run.clone()).unwrap();
        clock.set(1000);
        cache.get_or_run("young", run.clone()).unwrap();
        clock.set(5900);
        cache.get_or_run("last", run).unwrap();
        assert_eq!(keys(&cache), ["last", "young"]);
    }

    /// An aged entry whose background refresh still runs stays until the refresh ends, so the
    /// refresh's end clears the mark on the entry it set it on, and a key never has two
    /// refreshes at once.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_entry_being_refreshed_stays_until_its_refresh_ends() {
        let (clock, cache) = FakeClock::cache();
        let (held, run) = held(1);
        cache.get_or_run("k", run.clone()).unwrap();
        clock.set(3000);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        held.wait_started();
        // Aged past max_age, its refresh still under way: another key's keep leaves it.
        clock.set(5100);
        let (_calls, other) = counting();
        cache.get_or_run("other", other).unwrap();
        assert_eq!(keys(&cache), ["k", "other"]);
        // Served fresh at 5.1 s, then past half that value's age with the first refresh still
        // running: no second refresh starts.
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v2");
        clock.set(7700);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v2");
        assert_eq!(held.calls.load(Ordering::SeqCst), 3);
        held.release.send(()).unwrap();
        refreshes_done(&cache).await;
        // That refresh ended: the next read past half the age refreshes again.
        clock.set(7800);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v2");
        refreshes_done(&cache).await;
        assert_eq!(held.calls.load(Ordering::SeqCst), 4);
        // An aged entry whose refresh has ended leaves with the next keep.
        clock.set(20_000);
        let (_calls, other) = counting();
        cache.get_or_run("other", other).unwrap();
        assert_eq!(keys(&cache), ["other"]);
    }

    #[test]
    fn a_failure_is_never_kept() {
        let (_clock, cache) = FakeClock::cache();
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let run = move || match counter.fetch_add(1, Ordering::SeqCst) {
            0 => Err(Error::Model("configd timed out".into())),
            _ => Ok("b".to_string()),
        };
        let run = Arc::new(run);
        let first = Arc::clone(&run);
        assert!(cache.get_or_run("k", move || first()).is_err());
        let second = Arc::clone(&run);
        assert_eq!(cache.get_or_run("k", move || second()).unwrap(), "b");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_refresh_keeps_the_value_until_max_age_only() {
        let (clock, cache) = FakeClock::cache();
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let run = move || match counter.fetch_add(1, Ordering::SeqCst) {
            0 => Ok("a".to_string()),
            1 => Err(Error::Model("configd timed out".into())),
            _ => Ok("c".to_string()),
        };
        cache.get_or_run("k", run.clone()).unwrap();
        clock.set(3000);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "a");
        refreshes_done(&cache).await;
        clock.set(5000);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "c");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_write_empties_the_cache() {
        let (_clock, cache) = FakeClock::cache();
        let (calls, run) = counting();
        cache.get_or_run("a", run.clone()).unwrap();
        cache.get_or_run("b", run.clone()).unwrap();
        cache.forget_all();
        assert_eq!(cache.get_or_run("a", run.clone()).unwrap(), "v2");
        assert_eq!(cache.get_or_run("b", run).unwrap(), "v3");
        assert_eq!(calls.load(Ordering::SeqCst), 4);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_refresh_started_before_a_write_is_not_kept() {
        let (clock, cache) = FakeClock::cache();
        let (held, run) = held(1);
        cache.get_or_run("k", run.clone()).unwrap();
        clock.set(3000);
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        held.wait_started();
        cache.forget_all();
        held.release.send(()).unwrap();
        refreshes_done(&cache).await;
        clock.set(3100);
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v2");
        assert_eq!(held.calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_read_run_while_a_write_is_sent_is_not_kept() {
        let (_clock, cache) = FakeClock::cache();
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let writer = cache.clone();
        let run = move || {
            let call = counter.fetch_add(1, Ordering::SeqCst);
            if call == 0 {
                writer.forget_all();
            }
            Ok(format!("v{call}"))
        };
        // Its caller gets it, but it may predate the write, so the next read asks again.
        assert_eq!(cache.get_or_run("k", run.clone()).unwrap(), "v0");
        assert_eq!(cache.get_or_run("k", run).unwrap(), "v1");
    }

    #[test]
    fn a_read_is_a_get_a_search_or_a_listed_post() {
        use hyper::Method;
        let read = |method: Method, path: &str| is_read_request(&method, path);
        assert!(read(Method::GET, "/api/x/y"));
        assert!(read(Method::HEAD, "/api/x/y"));
        assert!(read(Method::POST, "/api/firewall/alias/search_item"));
        assert!(read(Method::POST, "/api/firewall/alias/searchItem?x=1"));
        assert!(read(Method::POST, "/api/kea/leases4/search/"));
        assert!(read(Method::POST, "/api/dnsmasq/leases/search/?x=1"));
        assert!(read(Method::POST, "/api/ipsec/service/status"));
        assert!(read(Method::POST, "/api/diagnostics/log/core/system"));
        assert!(!read(
            Method::POST,
            "/api/diagnostics/log/core/system/clear"
        ));
        assert!(!read(Method::POST, "/api/firewall/alias/set_item/1"));
        assert!(!read(Method::POST, "/api/core/service/restart/x"));
        assert!(!read(Method::POST, "/api/core/menu/set_favorite/"));
        assert!(!read(Method::POST, "/system_general.php"));
        assert!(!read(Method::POST, "/system_general.php?x=1"));
        assert!(!read(Method::POST, "/ferrowall/www/diag_backup.php"));
        assert!(!read(Method::DELETE, "/api/x/y"));
    }

    #[test]
    fn a_legacy_page_acting_through_a_link_is_not_a_read() {
        use hyper::Method;
        let read = |method: Method, path: &str| is_read_request(&method, path);
        assert!(read(Method::GET, "/firewall_schedule.php"));
        assert!(read(Method::GET, "/firewall_schedule.php?id=0"));
        assert!(read(Method::GET, "/api/x/y?act=del"));
        assert!(!read(Method::GET, "/firewall_schedule.php?act=del&id=0"));
        assert!(!read(Method::GET, "/firewall_schedule.php?id=0&act=del"));
        assert!(!read(
            Method::GET,
            "/ferrowall/www/firewall_schedule.php?act=del&id=0"
        ));
        assert!(!read(Method::HEAD, "/firewall_schedule.php?act=del&id=0"));
    }

    #[test]
    fn the_read_posts_are_the_uis_list() {
        let list: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(include_str!("../../../ui/src/readPosts.json")).unwrap();
        assert!(list.len() > 20);
        for path in list.keys() {
            let path = path.replace('*', "any");
            assert!(is_read_request(&hyper::Method::POST, &path), "{path}");
        }
    }
}
