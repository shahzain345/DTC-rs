use indexmap::IndexMap;

// Plain Chrome 131 on Windows, matching the wreq Chrome131 emulation profile
// (see client.rs — newer profiles get Cloudflare 403s). The working Python
// checker sends only User-Agent + Authorization and passes Cloudflare fine, so
// we do the same — no Sec-CH-UA / X-Super-Properties / cookie priming, all of
// which only add surface area for an inconsistency.
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Clone)]
pub struct Identity {
    pub api_domain: String,
    pub lang: String,
    ua: String,
}

impl Identity {
    pub fn stable() -> Self {
        Self {
            api_domain: "discord.com".into(),
            lang: "en-US".into(),
            ua: UA.into(),
        }
    }

    pub fn origin(&self) -> String {
        format!("https://{}", self.api_domain)
    }

    pub fn api_base(&self) -> String {
        format!("{}/api/v9", self.origin())
    }

    pub fn authed_headers(&self, token: &str) -> IndexMap<String, String> {
        let mut h = IndexMap::new();
        h.insert("User-Agent".into(), self.ua.clone());
        h.insert("Authorization".into(), token.into());
        h
    }
}
