use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use rand::Rng;

use super::client::HttpClient;

const TTL: Duration = Duration::from_secs(1800);

struct Cached {
    build: u64,
    at: Instant,
}

fn cache() -> &'static Mutex<HashMap<String, Cached>> {
    static C: OnceLock<Mutex<HashMap<String, Cached>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

pub async fn client_build_number(http: &HttpClient, domain: &str, fallback: u64) -> u64 {
    let ceiling = channel_ceiling(http, domain, fallback).await;
    let low = ceiling.saturating_sub(40).max(1);
    rand::thread_rng().gen_range(low..=ceiling)
}

async fn channel_ceiling(http: &HttpClient, domain: &str, fallback: u64) -> u64 {
    if let Some(c) = cache().lock().unwrap().get(domain) {
        if c.at.elapsed() <= TTL {
            return c.build;
        }
    }

    let build = scrape(http, domain).await.unwrap_or(fallback);
    cache().lock().unwrap().insert(
        domain.to_string(),
        Cached {
            build,
            at: Instant::now(),
        },
    );
    build
}

async fn scrape(http: &HttpClient, domain: &str) -> Option<u64> {
    let empty = IndexMap::new();
    let page = http
        .get(&format!("https://{domain}/login"), &empty)
        .await
        .ok()?
        .body;
    for asset in asset_scripts(&page).iter().rev() {
        let Ok(resp) = http
            .get(&format!("https://{domain}/assets/{asset}"), &empty)
            .await
        else {
            continue;
        };
        let body = resp.body.replace(' ', "");
        if let Some(n) = build_number_in(&body) {
            return Some(n);
        }
    }
    None
}

fn asset_scripts(page: &str) -> Vec<String> {
    const MARKER: &str = "<script defer src=\"/assets/";
    let mut out = Vec::new();
    for seg in page.split(MARKER).skip(1) {
        if let Some(end) = seg.find('"') {
            let name = &seg[..end];
            if name.ends_with(".js")
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
            {
                out.push(name.to_string());
            }
        }
    }
    out
}

fn build_number_in(body: &str) -> Option<u64> {
    let idx = body.find("buildNumber:\"")?;
    let rest = &body[idx + "buildNumber:\"".len()..];
    let end = rest.find('"')?;
    rest[..end].parse::<u64>().ok()
}
