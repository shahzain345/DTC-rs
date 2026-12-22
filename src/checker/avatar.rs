use std::sync::Arc;
use std::time::Duration;

use gpui::RenderImage;
use image::Frame;

/// Fetch a Discord CDN avatar and decode it into a GPUI-ready image.
///
/// Avatars are content-addressed on the CDN (not IP/token scored), so they go
/// direct — no proxy — which is faster and saves proxy bandwidth. Returns None on
/// any network or decode failure; a missing avatar just renders the placeholder.
pub async fn fetch(url: &str) -> Option<Arc<RenderImage>> {
    let client = wreq::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .ok()?;
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut rgba = image::load_from_memory(bytes).ok()?.into_rgba8();
    // GPUI's RenderImage expects BGRA byte order.
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(rgba)])))
}
