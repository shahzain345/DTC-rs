use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use indexmap::IndexMap;
use rand::Rng;
use serde_json::json;
use uuid::Uuid;

const CHROMIUM_VERSION: &str = "148.0.7778.280";
const ELECTRON_VERSION: &str = "42.7.1";
const OS_VERSION: &str = "10.0.26200";
const OS_SDK_VERSION: &str = "26200";

const SEC_CH_UA: &str = "\"Not/A)Brand\";v=\"99\", \"Chromium\";v=\"148\"";
const SEC_CH_UA_PLATFORM: &str = "\"Windows\"";

struct Channel {
    domain: &'static str,
    release_channel: &'static str,
    client_version: &'static str,
    native_build: u64,
    fallback_build: u64,
}

const CHANNELS: &[Channel] = &[
    Channel {
        domain: "discord.com",
        release_channel: "stable",
        client_version: "1.0.9254",
        native_build: 88466,
        fallback_build: 594031,
    },
    Channel {
        domain: "ptb.discord.com",
        release_channel: "ptb",
        client_version: "1.0.1214",
        native_build: 88456,
        fallback_build: 594031,
    },
    Channel {
        domain: "canary.discord.com",
        release_channel: "canary",
        client_version: "1.0.1115",
        native_build: 88523,
        fallback_build: 594278,
    },
];

#[derive(Clone)]
pub struct Identity {
    pub api_domain: String,
    pub release_channel: String,
    pub lang: String,
    client_version: String,
    native_build_number: u64,
    client_build_number: u64,
    ua: String,
}

impl Identity {
    pub fn random() -> Self {
        let mut rng = rand::thread_rng();
        let ch = &CHANNELS[rng.gen_range(0..CHANNELS.len())];
        let ua = format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             discord/{} Chrome/{CHROMIUM_VERSION} Electron/{ELECTRON_VERSION} Safari/537.36",
            ch.client_version
        );
        Self {
            api_domain: ch.domain.into(),
            release_channel: ch.release_channel.into(),
            lang: "en-US".into(),
            client_version: ch.client_version.into(),
            native_build_number: ch.native_build,
            client_build_number: ch.fallback_build,
            ua,
        }
    }

    pub async fn refresh_build_number(&mut self, http: &super::HttpClient) {
        self.client_build_number = super::build_number::client_build_number(
            http,
            &self.api_domain,
            self.client_build_number,
        )
        .await;
    }

    pub fn origin(&self) -> String {
        format!("https://{}", self.api_domain)
    }

    pub fn api_base(&self) -> String {
        format!("{}/api/v9", self.origin())
    }

    fn accept_language(&self) -> String {
        format!("{},en-PK;q=0.9", self.lang)
    }

    pub fn super_properties(&self) -> String {
        let props = json!({
            "os": "Windows",
            "browser": "Discord Client",
            "release_channel": self.release_channel,
            "client_version": self.client_version,
            "os_version": OS_VERSION,
            "os_arch": "x64",
            "app_arch": "x64",
            "system_locale": self.lang,
            "has_client_mods": false,
            "client_launch_id": Uuid::new_v4().to_string(),
            "browser_user_agent": self.ua,
            "browser_version": ELECTRON_VERSION,
            "os_sdk_version": OS_SDK_VERSION,
            "client_build_number": self.client_build_number,
            "native_build_number": self.native_build_number,
            "client_event_source": serde_json::Value::Null,
            "launch_signature": Uuid::new_v4().to_string(),
            "client_app_state": "focused",
        });
        STANDARD.encode(serde_json::to_vec(&props).unwrap_or_default())
    }

    pub fn authed_headers(&self, token: &str) -> IndexMap<String, String> {
        let mut h = IndexMap::new();
        h.insert("Accept".into(), "*/*".into());
        h.insert("Accept-Encoding".into(), "gzip, deflate, br, zstd".into());
        h.insert("Accept-Language".into(), self.accept_language());
        h.insert("Authorization".into(), token.into());
        h.insert("Content-Type".into(), "application/json".into());
        h.insert("Origin".into(), self.origin());
        h.insert("Referer".into(), format!("{}/channels/@me", self.origin()));
        h.insert("Sec-CH-UA".into(), SEC_CH_UA.into());
        h.insert("Sec-CH-UA-Mobile".into(), "?0".into());
        h.insert("Sec-CH-UA-Platform".into(), SEC_CH_UA_PLATFORM.into());
        h.insert("Sec-Fetch-Dest".into(), "empty".into());
        h.insert("Sec-Fetch-Mode".into(), "cors".into());
        h.insert("Sec-Fetch-Site".into(), "same-origin".into());
        h.insert("User-Agent".into(), self.ua.clone());
        h.insert("X-Debug-Options".into(), "bugReporterEnabled".into());
        h.insert("X-Discord-Locale".into(), self.lang.clone());
        h.insert("X-Discord-Timezone".into(), "Asia/Karachi".into());
        h.insert("X-Super-Properties".into(), self.super_properties());
        h.insert("Priority".into(), "u=1, i".into());
        h
    }
}
