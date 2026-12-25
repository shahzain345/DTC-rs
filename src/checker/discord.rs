use anyhow::Result;
use serde_json::{json, Value};

use crate::net::{HttpClient, Identity};

const DISCORD_EPOCH: u64 = 1420070400000;

const PREMIUM_TYPES: &[(u64, &str)] = &[
    (0, "None"),
    (1, "Nitro Classic"),
    (2, "Nitro"),
    (3, "Nitro Basic"),
];

const BADGES: &[(u64, &str)] = &[
    (1 << 0, "Discord Staff"),
    (1 << 1, "Partnered Server Owner"),
    (1 << 2, "HypeSquad Events"),
    (1 << 3, "Bug Hunter Level 1"),
    (1 << 6, "HypeSquad Bravery"),
    (1 << 7, "HypeSquad Brilliance"),
    (1 << 8, "HypeSquad Balance"),
    (1 << 9, "Early Supporter"),
    (1 << 14, "Bug Hunter Level 2"),
    (1 << 17, "Early Verified Bot Developer"),
    (1 << 18, "Moderator Programs Alumni"),
    (1 << 22, "Active Developer"),
];

pub fn decode_badges(flags: u64) -> Vec<String> {
    BADGES
        .iter()
        .filter(|(bit, _)| flags & bit != 0)
        .map(|(_, name)| name.to_string())
        .collect()
}

pub fn premium_name(pt: u64) -> &'static str {
    PREMIUM_TYPES
        .iter()
        .find(|(v, _)| *v == pt)
        .map(|(_, n)| *n)
        .unwrap_or("Unknown")
}

pub fn snowflake_age_days(id: &str) -> Option<i64> {
    let sf: u64 = id.parse().ok()?;
    let ms = (sf >> 22) + DISCORD_EPOCH;
    let created = ms / 1000;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(((now - created) / 86400) as i64)
}

pub fn snowflake_date(id: &str) -> Option<String> {
    let sf: u64 = id.parse().ok()?;
    let ms = (sf >> 22) + DISCORD_EPOCH;
    let secs = ms / 1000;
    let days_since_epoch = secs / 86400;
    let (y, m, d) = days_to_ymd(days_since_epoch);
    Some(format!("{y}-{m:02}-{d:02}"))
}

fn days_to_ymd(days: u64) -> (u64, u64, u64) {
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

#[derive(Clone, Debug, Default)]
pub struct TokenInfo {
    pub status: String,
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub bio: String,
    pub has_avatar: bool,
    pub avatar_hash: String,
    pub nitro: String,
    pub nitro_trial: Option<String>,
    pub badges: Vec<String>,
    pub guilds: i64,
    pub guilds_owned: i64,
    pub friends: i64,
    pub phone: String,
    pub email: String,
    pub email_verified: bool,
    pub mfa: bool,
    pub connections: Vec<String>,
    pub payment_sources: Vec<String>,
    pub created_at: String,
    pub age_days: i64,
}

impl TokenInfo {
    /// Discord CDN avatar URL (animated .gif for a_-prefixed hashes), or the
    /// account's default embed avatar when none is set.
    pub fn avatar_url(&self) -> String {
        if !self.avatar_hash.is_empty() {
            let ext = if self.avatar_hash.starts_with("a_") {
                "gif"
            } else {
                "png"
            };
            format!(
                "https://cdn.discordapp.com/avatars/{}/{}.{ext}?size=64",
                self.id, self.avatar_hash
            )
        } else {
            let idx = self.id.parse::<u64>().map(|n| (n >> 22) % 6).unwrap_or(0);
            format!("https://cdn.discordapp.com/embed/avatars/{idx}.png")
        }
    }
}

pub struct RetryableError(pub String);

/// Pulls the Discord token out of an input line in any of these shapes:
/// `token`, `email:pass:token`, or `email:pass:token:email_pass`. The token is
/// the colon-separated field matching Discord's token shape (three base64url
/// segments, or an `mfa.` token); if none matches, fall back to the last field.
fn extract_token(line: &str) -> &str {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"^(?:mfa\.[\w-]{20,}|[\w-]{20,}\.[\w-]{5,}\.[\w-]{20,})$").unwrap()
    });
    let line = line.trim();
    line.split(':')
        .map(str::trim)
        .find(|p| re.is_match(p))
        .or_else(|| line.split(':').map(str::trim).last())
        .unwrap_or(line)
}

pub async fn check_token(
    full_token: &str,
    proxy: Option<&str>,
    checks: &crate::config::Checks,
    _log: &crate::log::Logger,
    _show_cookie_names: bool,
) -> Result<TokenInfo, RetryableError> {
    let token = extract_token(full_token);

    let identity = Identity::stable();
    let http = HttpClient::new(proxy).map_err(|e| RetryableError(format!("client error: {e}")))?;

    // Go straight to the API, exactly like the proven Python checker: a clean
    // Chrome TLS fingerprint + minimal headers. No cookie priming or build-number
    // scraping — those extra requests only add surface area for a 403.
    let api = identity.api_base();
    let headers = identity.authed_headers(token);

    let me_resp = http
        .get(&format!("{api}/users/@me"), &headers)
        .await
        .map_err(|e| RetryableError(format!("profile error: {e}")))?;

    if me_resp.status == 401 {
        return Ok(TokenInfo {
            status: "INVALID".into(),
            ..Default::default()
        });
    }
    if me_resp.status == 403 {
        let detail = me_resp.json();
        // Discord's 40002 code specifically means account verification is
        // required. A generic 403 can also mean a request/client rejection.
        return Ok(TokenInfo {
            status: if detail["code"].as_i64() == Some(40002) {
                "LOCKED".into()
            } else if detail["code"].as_i64() == Some(40333) {
                "HTTP 403 (Cloudflare blocked request; code 40333)".into()
            } else {
                format!(
                    "HTTP 403 (code {}, message {})",
                    detail["code"],
                    detail["message"].as_str().unwrap_or("unknown")
                )
            },
            ..Default::default()
        });
    }
    if me_resp.status == 429 || (500..=599).contains(&me_resp.status) {
        let detail = me_resp.json();
        return Err(RetryableError(format!(
            "/users/@me HTTP {} (code {}, message {})",
            me_resp.status,
            detail["code"],
            detail["message"].as_str().unwrap_or("unknown")
        )));
    }
    if me_resp.status != 200 {
        return Ok(TokenInfo {
            status: format!("HTTP {}", me_resp.status),
            ..Default::default()
        });
    }

    let me = me_resp.json();
    if me.is_null() {
        return Err(RetryableError("/users/@me profile was empty".into()));
    }

    let uid = me["id"].as_str().unwrap_or("").to_string();
    let premium = me["premium_type"].as_u64().unwrap_or(0);
    let flags = me["public_flags"].as_u64().unwrap_or(0);

    let mut info = TokenInfo {
        status: "VALID".into(),
        id: uid.clone(),
        username: me["username"].as_str().unwrap_or("").to_string(),
        display_name: me["global_name"]
            .as_str()
            .or(me["display_name"].as_str())
            .unwrap_or("")
            .to_string(),
        bio: me["bio"].as_str().unwrap_or("").trim().to_string(),
        has_avatar: me["avatar"].as_str().is_some(),
        avatar_hash: me["avatar"].as_str().unwrap_or("").to_string(),
        nitro: premium_name(premium).to_string(),
        badges: decode_badges(flags),
        email: me["email"].as_str().unwrap_or("").to_string(),
        email_verified: me["verified"].as_bool().unwrap_or(false),
        phone: me["phone"].as_str().unwrap_or("").to_string(),
        mfa: me["mfa_enabled"].as_bool().unwrap_or(false),
        created_at: snowflake_date(&uid).unwrap_or_else(|| "?".into()),
        age_days: snowflake_age_days(&uid).unwrap_or(-1),
        guilds: -1,
        guilds_owned: -1,
        friends: -1,
        nitro_trial: None,
        connections: vec![],
        payment_sources: vec![],
    };

    if checks.guilds {
        if let Ok(resp) = http.get(&format!("{api}/users/@me/guilds"), &headers).await {
            if resp.status == 200 {
                if let Some(arr) = resp.json().as_array() {
                    info.guilds = arr.len() as i64;
                    info.guilds_owned = arr.iter().filter(|g| g["owner"].as_bool() == Some(true)).count() as i64;
                }
            }
        }
    }

    if checks.friends {
        if let Ok(resp) = http.get(&format!("{api}/users/@me/relationships"), &headers).await {
            if resp.status == 200 {
                if let Some(arr) = resp.json().as_array() {
                    info.friends = arr.iter().filter(|r| r["type"].as_u64() == Some(1)).count() as i64;
                }
            }
        }
    }

    if checks.connections {
        if let Ok(resp) = http.get(&format!("{api}/users/@me/connections"), &headers).await {
            if resp.status == 200 {
                if let Some(arr) = resp.json().as_array() {
                    info.connections = arr
                        .iter()
                        .map(|c| {
                            format!(
                                "{}:{}",
                                c["type"].as_str().unwrap_or("?"),
                                c["name"].as_str().unwrap_or("?")
                            )
                        })
                        .collect();
                }
            }
        }
    }

    if checks.billing {
        if let Ok(resp) = http
            .get(&format!("{api}/users/@me/billing/payment-sources"), &headers)
            .await
        {
            if resp.status == 200 {
                if let Some(arr) = resp.json().as_array() {
                    info.payment_sources = arr
                        .iter()
                        .filter(|p| !p["invalid"].as_bool().unwrap_or(false))
                        .map(|p| match p["type"].as_u64() {
                            Some(1) => "card".into(),
                            Some(2) => "paypal".into(),
                            Some(t) => format!("type-{t}"),
                            None => "unknown".into(),
                        })
                        .collect();
                }
            }
        }
    }

    if checks.nitro_trial {
        if let Ok(resp) = http
            .post_json(
                &format!("{api}/users/@me/billing/user-offer"),
                &headers,
                &json!({}),
            )
            .await
        {
            if resp.status == 200 {
                let data = resp.json();
                if let Some(offer) = data.get("user_trial_offer").filter(|o| !o.is_null()) {
                    let trial = offer.get("subscription_trial").unwrap_or(&Value::Null);
                    let interval = trial["interval"].as_u64().unwrap_or(0);
                    let count = trial["interval_count"].as_u64().unwrap_or(0);
                    let unit = match interval {
                        1 => "month",
                        2 => "year",
                        3 => "day",
                        _ => "?",
                    };
                    let human = if unit == "day" && count > 0 && count % 7 == 0 {
                        let w = count / 7;
                        format!("{w} week{}", if w != 1 { "s" } else { "" })
                    } else {
                        format!("{count} {unit}{}", if count != 1 { "s" } else { "" })
                    };
                    info.nitro_trial = Some(human);
                }
            }
        }
    }

    Ok(info)
}
