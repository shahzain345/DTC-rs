use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::RenderImage;
use rand::seq::SliceRandom;
use tokio::sync::Semaphore;
use tokio::time::sleep;

use crate::checker::avatar;
use crate::checker::discord::{check_token, RetryableError, TokenInfo};
use crate::checker::filters::matches_filters;
use crate::config::Config;
use crate::log::Logger;

/// Shared, growing list of checked accounts the UI renders as a table. Cleared at
/// the start of each run; appended to as results stream in. `rev` bumps on every
/// change — a push OR a late avatar fill — so the UI knows to repaint even when the
/// row count is unchanged.
pub struct Results {
    pub rows: Mutex<Vec<ResultRow>>,
    pub rev: AtomicUsize,
}

impl Results {
    pub fn new() -> Self {
        Self {
            rows: Mutex::new(Vec::new()),
            rev: AtomicUsize::new(0),
        }
    }
    pub fn len(&self) -> usize {
        self.rows.lock().unwrap().len()
    }
    pub fn rev(&self) -> usize {
        self.rev.load(Ordering::Relaxed)
    }
    pub fn clear(&self) {
        self.rows.lock().unwrap().clear();
        self.rev.fetch_add(1, Ordering::Relaxed);
    }
    fn touch(&self) {
        self.rev.fetch_add(1, Ordering::Relaxed);
    }
}

impl Default for Results {
    fn default() -> Self {
        Self::new()
    }
}

pub type ResultStore = Arc<Results>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResultKind {
    Matched,
    Unmatched,
    Locked,
}

pub struct ResultRow {
    pub kind: ResultKind,
    pub username: String,
    pub display_name: String,
    pub created: String,
    pub email_verified: bool,
    pub phone_verified: bool,
    pub nitro: String,
    pub nitro_trial: bool,
    pub badges: usize,
    pub guilds: i64,
    pub friends: i64,
    pub token: String,
    pub avatar: Option<Arc<RenderImage>>,
}

#[derive(Default)]
pub struct Stats {
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    pub valid: AtomicUsize,
    pub matched: AtomicUsize,
    pub unmatched: AtomicUsize,
    pub locked: AtomicUsize,
    pub invalid: AtomicUsize,
    pub errors: AtomicUsize,
}

impl Stats {
    pub fn snapshot(&self) -> StatsSnapshot {
        StatsSnapshot {
            total: self.total.load(Ordering::Relaxed),
            done: self.done.load(Ordering::Relaxed),
            valid: self.valid.load(Ordering::Relaxed),
            matched: self.matched.load(Ordering::Relaxed),
            unmatched: self.unmatched.load(Ordering::Relaxed),
            locked: self.locked.load(Ordering::Relaxed),
            invalid: self.invalid.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct StatsSnapshot {
    pub total: usize,
    pub done: usize,
    pub valid: usize,
    pub matched: usize,
    pub unmatched: usize,
    pub locked: usize,
    pub invalid: usize,
    pub errors: usize,
}

#[derive(Clone)]
pub struct RunHandle {
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    pub stats: Arc<Stats>,
}

impl RunHandle {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(String::new())),
            stats: Arc::new(Stats::default()),
        }
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub fn set_status(&self, s: impl Into<String>) {
        *self.status.lock().unwrap() = s.into();
    }
    pub fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }
}

impl Default for RunHandle {
    fn default() -> Self {
        Self::new()
    }
}

/// Append a line to a configured output file (enabled gate + path resolution
/// handled by the caller). Creates parent directories as needed.
fn append_line(path: &str, line: &str) {
    use std::io::Write;
    let full = crate::config::resolve_output(path);
    if let Some(parent) = full.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&full)
    {
        let _ = writeln!(f, "{line}");
    }
}

fn normalize_proxy(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if line.contains("://") {
        return Some(line.to_string());
    }
    if line.contains('@') {
        return Some(format!("http://{line}"));
    }
    let parts: Vec<&str> = line.split(':').collect();
    match parts.len() {
        2 => Some(format!("http://{line}")),
        4 => Some(format!(
            "http://{}:{}@{}:{}",
            parts[2], parts[3], parts[0], parts[1]
        )),
        _ => None,
    }
}

pub async fn run(
    cfg: Config,
    tokens: Vec<String>,
    proxies_raw: Vec<String>,
    log: Logger,
    handle: RunHandle,
    results: ResultStore,
) {
    let proxies: Vec<String> = if cfg.proxyless {
        Vec::new()
    } else {
        proxies_raw
            .iter()
            .filter_map(|l| normalize_proxy(l))
            .collect()
    };

    handle.stats.total.store(tokens.len(), Ordering::Relaxed);
    log.info(format!(
        "checking {} token(s) with {} thread(s) | proxies: {}",
        tokens.len(),
        cfg.threads,
        if cfg.proxyless {
            "proxyless".to_string()
        } else {
            format!("{} loaded", proxies.len())
        }
    ));
    if !cfg.proxyless && proxies.is_empty() {
        log.warn("no proxies loaded and proxyless is off — requests go direct");
    }

    let sem = Arc::new(Semaphore::new(cfg.threads.max(1)));
    let proxies = Arc::new(proxies);
    let cfg = Arc::new(cfg);
    let mut workers = Vec::new();

    for token in tokens {
        if handle.cancelled() {
            break;
        }
        let permit = match sem.clone().acquire_owned().await {
            Ok(p) => p,
            Err(_) => break,
        };
        if handle.cancelled() {
            break;
        }
        let cfg = cfg.clone();
        let proxies = proxies.clone();
        let log = log.clone();
        let handle = handle.clone();
        let results = results.clone();
        workers.push(tokio::spawn(async move {
            process(token, cfg, proxies, log, handle, results).await;
            drop(permit);
        }));
    }

    for w in workers {
        let _ = w.await;
    }

    let s = handle.stats.snapshot();
    log.success(format!(
        "done | matched {} unmatched {} locked {} invalid {} errors {} (valid {}/{})",
        s.matched, s.unmatched, s.locked, s.invalid, s.errors, s.valid, s.total
    ));
    handle.set_status("DONE");
}

async fn process(
    full_token: String,
    cfg: Arc<Config>,
    proxies: Arc<Vec<String>>,
    log: Logger,
    handle: RunHandle,
    results: ResultStore,
) {
    let short = short_tok(&full_token);
    let mut attempt = 0usize;

    loop {
        if handle.cancelled() {
            return;
        }
        attempt += 1;
        let proxy = pick_proxy(&proxies);

        let show_cookie_names = handle.stats.total.load(Ordering::Relaxed) <= 10;
        match check_token(&full_token, proxy.as_deref(), &cfg.checks, &log, show_cookie_names).await {
            Ok(info) => {
                // Push the row immediately (avatar fills in after), then fetch the
                // avatar in the background so the table stays responsive.
                if let Some((idx, url)) = report(&full_token, &info, &cfg, &log, &handle, &results) {
                    let results = results.clone();
                    tokio::spawn(async move {
                        if let Some(img) = avatar::fetch(&url).await {
                            {
                                let mut rows = results.rows.lock().unwrap();
                                if let Some(row) = rows.get_mut(idx) {
                                    row.avatar = Some(img);
                                }
                            }
                            results.touch();
                        }
                    });
                }
                handle.stats.done.fetch_add(1, Ordering::Relaxed);
                return;
            }
            Err(RetryableError(msg)) => {
                let cap = cfg.retry.max_attempts;
                if cap != 0 && attempt >= cap {
                    log.error(format!("{short} gave up after {attempt}: {msg}"));
                    handle.stats.errors.fetch_add(1, Ordering::Relaxed);
                    handle.stats.done.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                let delay = (cfg.retry.backoff_s
                    * 2f64.powi((attempt - 1).min(6) as i32))
                .min(cfg.retry.max_backoff_s);
                log.warn(format!(
                    "{short} {msg} — retry {} with fresh proxy in {delay:.0}s",
                    attempt + 1
                ));
                if delay > 0.0 {
                    sleep(Duration::from_secs_f64(delay)).await;
                }
            }
        }
    }
}

fn pick_proxy(proxies: &[String]) -> Option<String> {
    if proxies.is_empty() {
        None
    } else {
        proxies.choose(&mut rand::thread_rng()).cloned()
    }
}

/// Logs, tallies, files the token, and appends a table row. Returns
/// `(row_index, avatar_url)` for rows that carry a profile (valid/locked) so the
/// caller can fetch the avatar in the background; `None` for invalid / errors.
fn report(
    full_token: &str,
    info: &TokenInfo,
    cfg: &Config,
    log: &Logger,
    handle: &RunHandle,
    results: &ResultStore,
) -> Option<(usize, String)> {
    let stats = &handle.stats;

    let out = &cfg.outputs;

    if info.status == "INVALID" {
        log.error(format!("{} INVALID", short_tok(full_token)));
        stats.invalid.fetch_add(1, Ordering::Relaxed);
        if out.invalid_enabled {
            append_line(&out.invalid_path, full_token);
        }
        return None;
    }

    if info.status.starts_with("HTTP") {
        log.warn(format!("{} unexpected {}", short_tok(full_token), info.status));
        stats.errors.fetch_add(1, Ordering::Relaxed);
        return None;
    }

    let is_locked = info.status == "LOCKED";
    let matched = !is_locked && matches_filters(info, &cfg.filters);

    let trial = info
        .nitro_trial
        .as_ref()
        .map(|d| format!("YES ({d})"))
        .unwrap_or_else(|| "no".to_string());
    let pay = if info.payment_sources.is_empty() {
        "-".to_string()
    } else {
        info.payment_sources.join(", ")
    };
    let email = if info.email.is_empty() { "-" } else { &info.email };

    let header = if is_locked {
        "LOCKED".to_string()
    } else if matched {
        "VALID/MATCH".to_string()
    } else {
        "VALID/no-match".to_string()
    };

    let line = format!(
        "[{header}] {} ({}) | {} | trial={trial} | guilds={} friends={} | phone={} | pay={pay} | email={email} | {}",
        info.username,
        if info.display_name.is_empty() { "-" } else { &info.display_name },
        info.nitro,
        na(info.guilds),
        na(info.friends),
        if info.phone.is_empty() { "no" } else { "yes" },
        info.created_at
    );

    let kind = if is_locked {
        log.warn(line);
        if out.locked_enabled {
            append_line(&out.locked_path, full_token);
        }
        stats.locked.fetch_add(1, Ordering::Relaxed);
        ResultKind::Locked
    } else {
        if matched {
            log.success(line);
        } else {
            log.info(line);
        }
        // Every working token goes to the "worked" file; the filter-passing subset
        // additionally goes to the "matched" file.
        if out.worked_enabled {
            append_line(&out.worked_path, full_token);
        }
        if matched && out.matched_enabled {
            append_line(&out.matched_path, full_token);
        }
        stats.valid.fetch_add(1, Ordering::Relaxed);
        if matched {
            stats.matched.fetch_add(1, Ordering::Relaxed);
            ResultKind::Matched
        } else {
            stats.unmatched.fetch_add(1, Ordering::Relaxed);
            ResultKind::Unmatched
        }
    };

    let row = ResultRow {
        kind,
        username: info.username.clone(),
        display_name: info.display_name.clone(),
        created: info.created_at.clone(),
        email_verified: info.email_verified,
        phone_verified: !info.phone.is_empty(),
        nitro: info.nitro.clone(),
        nitro_trial: info.nitro_trial.is_some(),
        badges: info.badges.len(),
        guilds: info.guilds,
        friends: info.friends,
        token: full_token.to_string(),
        avatar: None,
    };
    let url = info.avatar_url();
    let idx = {
        let mut rows = results.rows.lock().unwrap();
        rows.push(row);
        rows.len() - 1
    };
    results.touch();
    Some((idx, url))
}

fn na(v: i64) -> String {
    if v < 0 {
        "n/a".to_string()
    } else {
        v.to_string()
    }
}

fn short_tok(t: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    t.hash(&mut hasher);
    format!("input-{:016x}", hasher.finish())
}
