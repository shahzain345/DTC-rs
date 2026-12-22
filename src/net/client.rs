use anyhow::{anyhow, Result};
use indexmap::IndexMap;
use wreq::header::{HeaderMap, HeaderName, HeaderValue, OrigHeaderMap};
use wreq::{Client, Emulation, IntoEmulation, Proxy};
use wreq_util::{Emulation as EmulationPreset, Platform, Profile};

const HEADER_ORDER: &[&str] = &[
    "sec-ch-ua",
    "sec-ch-ua-mobile",
    "sec-ch-ua-platform",
    "upgrade-insecure-requests",
    "accept",
    "sec-fetch-site",
    "sec-fetch-mode",
    "sec-fetch-user",
    "sec-fetch-dest",
    "accept-encoding",
    "accept-language",
    "priority",
    "authorization",
    "content-type",
    "origin",
    "referer",
    "user-agent",
    "x-debug-options",
    "x-discord-locale",
    "x-discord-timezone",
    "x-fingerprint",
    "x-super-properties",
];

fn emulation() -> Emulation {
    let mut emu = EmulationPreset::builder()
        .profile(Profile::Chrome149)
        .platform(Platform::Windows)
        .build()
        .into_emulation();
    if let Some(tls) = emu.tls_options.as_mut() {
        tls.pre_shared_key = false;
    }
    if let Some(h2) = emu.http2_options.as_mut() {
        let jitter: i64 = if rand::random::<bool>() { 1 } else { -1 };
        h2.initial_conn_window_size = (h2.initial_conn_window_size as i64 + jitter).max(0) as u32;
    }

    let mut order = OrigHeaderMap::new();
    for name in HEADER_ORDER {
        order.insert(*name);
    }
    emu.orig_headers = order;
    emu
}

pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

impl HttpResponse {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

#[derive(Clone)]
pub struct HttpClient {
    inner: Client,
}

impl HttpClient {
    pub fn new(proxy: Option<&str>) -> Result<Self> {
        let mut builder = Client::builder().emulation(emulation());

        if let Some(proxy) = proxy.map(str::trim).filter(|p| !p.is_empty()) {
            let url = if proxy.starts_with("http") {
                proxy.to_string()
            } else {
                format!("http://{proxy}")
            };
            builder = builder.proxy(Proxy::all(url)?);
        }
        Ok(Self {
            inner: builder.build()?,
        })
    }

    fn header_map(headers: &IndexMap<String, String>) -> Result<HeaderMap> {
        let mut map = HeaderMap::new();
        for (k, v) in headers {
            let name = HeaderName::from_bytes(k.as_bytes()).map_err(|e| anyhow!(e))?;
            let value = HeaderValue::from_str(v).map_err(|e| anyhow!(e))?;
            map.insert(name, value);
        }
        Ok(map)
    }

    pub async fn get(&self, url: &str, headers: &IndexMap<String, String>) -> Result<HttpResponse> {
        let resp = self
            .inner
            .get(url)
            .headers(Self::header_map(headers)?)
            .send()
            .await?;
        let status = resp.status().as_u16();
        let body = resp.text().await?;
        Ok(HttpResponse { status, body })
    }

    pub async fn post_json(
        &self,
        url: &str,
        headers: &IndexMap<String, String>,
        body: &serde_json::Value,
    ) -> Result<HttpResponse> {
        let resp = self
            .inner
            .post(url)
            .headers(Self::header_map(headers)?)
            .json(body)
            .send()
            .await?;
        let status = resp.status().as_u16();
        let text = resp.text().await?;
        Ok(HttpResponse { status, body: text })
    }
}
