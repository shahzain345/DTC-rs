use std::borrow::Cow;
use std::sync::Arc;

use anyhow::Result;
use gpui::{AssetSource, RenderImage, SharedString};
use image::Frame;

const LOGO: &[u8] = include_bytes!("../assets/cratex_logo.png");

pub fn logo() -> Arc<RenderImage> {
    let mut rgba = image::load_from_memory(LOGO)
        .expect("decode embedded cratex_logo.png")
        .into_rgba8();

    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(rgba)]))
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.ends_with("cratex_logo.png") {
            Ok(Some(Cow::Borrowed(LOGO)))
        } else {
            Ok(None)
        }
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec!["cratex_logo.png".into()])
    }
}
