use crate::checker::discord::TokenInfo;
use crate::config::Filters;

fn classify_char(ch: char) -> char {
    let c = ch.to_ascii_lowercase();
    if c.is_ascii_lowercase() {
        'l'
    } else if c.is_ascii_digit() {
        'n'
    } else if c == '.' || c == '_' {
        's'
    } else {
        '?'
    }
}

/// Match a username against a single compact code like "4l", "4n", "4c", "semi 4l".
pub fn username_matches_pattern(username: &str, pattern: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    if pat.is_empty() || username.is_empty() {
        return false;
    }
    let (semi, rest) = if let Some(r) = pat.strip_prefix("semi ") {
        (true, r.trim())
    } else {
        (false, pat.as_str())
    };
    // rest = <digits><kind>, kind one of c/l/n
    let kind = rest.chars().last().unwrap_or(' ');
    if !matches!(kind, 'c' | 'l' | 'n') {
        return false;
    }
    let num: usize = match rest[..rest.len() - 1].trim().parse() {
        Ok(n) => n,
        Err(_) => return false,
    };
    let name: Vec<char> = username.chars().collect();
    if name.len() != num {
        return false;
    }
    let classes: Vec<char> = name.iter().map(|c| classify_char(*c)).collect();
    if classes.iter().any(|c| *c == '?') {
        return false;
    }
    if semi {
        return num >= 2
            && (classes[0] == 'n' || classes[0] == 's')
            && classes[1..].iter().all(|c| *c == 'l');
    }
    match kind {
        'c' => true,
        'l' => classes.iter().all(|c| *c == 'l'),
        'n' => classes.iter().all(|c| *c == 'n'),
        _ => false,
    }
}

pub fn username_matches_any(username: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|p| username_matches_pattern(username, p))
}

/// The descriptors a username satisfies, always including the length code "Nc".
#[allow(dead_code)]
pub fn username_shape(username: &str) -> Vec<String> {
    if username.is_empty() {
        return vec![];
    }
    let name: Vec<char> = username.chars().collect();
    let n = name.len();
    let classes: Vec<char> = name.iter().map(|c| classify_char(*c)).collect();
    if classes.iter().any(|c| *c == '?') {
        return vec![];
    }
    let mut tags = vec![format!("{n}c")];
    if classes.iter().all(|c| *c == 'l') {
        tags.push(format!("{n}l"));
    } else if classes.iter().all(|c| *c == 'n') {
        tags.push(format!("{n}n"));
    } else if n >= 2 && (classes[0] == 'n' || classes[0] == 's') && classes[1..].iter().all(|c| *c == 'l') {
        tags.push(format!("semi {n}l"));
    }
    tags
}

/// True if the account passes the configured filters. Mirrors tucans matches_filters.
pub fn matches_filters(info: &TokenInfo, filters: &Filters) -> bool {
    if !filters.enabled {
        return true;
    }
    let mut results: Vec<bool> = Vec::new();

    let mut add = |active: bool, passed: bool| {
        if active {
            results.push(passed);
        }
    };

    add(filters.require_nitro_trial, info.nitro_trial.is_some());
    add(
        filters.require_nitro,
        info.nitro != "None" && !info.nitro.is_empty(),
    );
    add(filters.require_bio, !info.bio.trim().is_empty());
    add(filters.require_avatar, info.has_avatar);
    add(filters.require_phone, !info.phone.is_empty());
    add(filters.require_badges, !info.badges.is_empty());
    add(
        filters.require_payment_source,
        !info.payment_sources.is_empty(),
    );
    add(filters.require_connections, !info.connections.is_empty());
    add(filters.require_mfa, info.mfa);
    add(filters.require_email_verified, info.email_verified);
    add(
        filters.require_username,
        username_matches_any(&info.username, &filters.username_patterns),
    );

    // min_* (> 0 active): value must be >= min; unknown (-1) fails.
    let ge = |val: i64, min: i64| val >= 0 && val >= min;
    if filters.min_guilds > 0 {
        results.push(ge(info.guilds, filters.min_guilds));
    }
    if filters.min_friends > 0 {
        results.push(ge(info.friends, filters.min_friends));
    }
    if filters.min_age_days > 0 {
        results.push(ge(info.age_days, filters.min_age_days));
    }

    // max_* (>= 0 active, -1 disabled): value must be <= max; unknown fails.
    let le = |val: i64, max: i64| val >= 0 && val <= max;
    if filters.max_guilds >= 0 {
        results.push(le(info.guilds, filters.max_guilds));
    }
    if filters.max_friends >= 0 {
        results.push(le(info.friends, filters.max_friends));
    }
    if filters.max_age_days >= 0 {
        results.push(le(info.age_days, filters.max_age_days));
    }

    if results.is_empty() {
        return true;
    }
    if filters.match_mode.to_ascii_lowercase() == "any" {
        results.iter().any(|r| *r)
    } else {
        results.iter().all(|r| *r)
    }
}
