use anyhow::{anyhow, Result};
use indexmap::IndexMap;
use std::sync::Arc;
use wreq::cookie::Jar;
use wreq::header::{HeaderMap, HeaderName, HeaderValue, SET_COOKIE};
use wreq::{Client, Emulation, IntoEmulation, Proxy};
use wreq_util::{Emulation as EmulationPreset, Platform, Profile};

fn emulation() -> Emulation {
    // Chrome 131 — NOT a newer profile. Verified empirically against
    // discord.com's Cloudflare (direct, no proxy): Chrome 132+ profiles in
    // wreq-util (which switched to CURVES_3 / X25519MLKEM768 + http2_options!(3))
    // get 403 "internal network error" code 40333, while Chrome 131 and below
    // return a clean 401. curl, Python tls_client, Firefox/Safari/Edge profiles
    // all pass too — it is specifically wreq's v132+ Chrome fingerprint that
    // Cloudflare blocks. Chrome 131 is the newest profile that passes.
    //
    // We also do NOT override `orig_headers`: forcing a custom header order
    // produces a non-Chrome HTTP/2 HEADERS frame that mismatches the TLS
    // fingerprint. Let the profile emit Chrome's natural header order.
    EmulationPreset::builder()
        .profile(Profile::Chrome131)
        .platform(Platform::Windows)
        .build()
        .into_emulation()
}

pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub set_cookie_names: Vec<String>,
}

impl HttpResponse {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

#[derive(Clone)]
pub struct HttpClient {
    inner: Client,
    cookies: Arc<Jar>,
}

impl HttpClient {
    pub fn new(proxy: Option<&str>) -> Result<Self> {
        // A cookie jar mirrors the Python tls_client session: cookies Discord
        // sets on the first request (e.g. __cf_bm) are carried on the next.
        let cookies = Arc::new(Jar::default());
        let mut builder = Client::builder()
            .emulation(emulation())
            .cookie_provider(cookies.clone());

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
            cookies,
        })
    }

    pub fn cookie_names_for(&self, url: &str) -> Vec<String> {
        self.cookies
            .matches(url)
            .map(|cookie| cookie.name().to_string())
            .collect()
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
        let set_cookie_names = resp.headers().get_all(SET_COOKIE).iter().filter_map(|value| {
            value.to_str().ok()?.split_once('=').map(|(name, _)| name.trim().to_string())
        }).collect();
        let body = resp.text().await?;
        Ok(HttpResponse { status, body, set_cookie_names })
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
        let set_cookie_names = resp.headers().get_all(SET_COOKIE).iter().filter_map(|value| {
            value.to_str().ok()?.split_once('=').map(|(name, _)| name.trim().to_string())
        }).collect();
        let text = resp.text().await?;
        Ok(HttpResponse { status, body: text, set_cookie_names })
    }
}
