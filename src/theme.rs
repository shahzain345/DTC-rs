#![allow(dead_code)]
use gpui::{px, rgb, rgba, Hsla, Pixels};

pub const CREAM: u32 = 0xd8c8b0;
pub const RED: u32 = 0xce1214;

pub fn black() -> Hsla {
    rgb(0x050505).into()
}
pub fn panel() -> Hsla {
    rgb(0x0c0c0c).into()
}
pub fn raised() -> Hsla {
    rgb(0x1a1916).into()
}

pub fn white() -> Hsla {
    rgb(0xe8e4dc).into()
}
pub fn cream() -> Hsla {
    rgb(CREAM).into()
}

pub fn dim() -> Hsla {
    rgb(0x928b7e).into()
}

pub fn ts() -> Hsla {
    rgb(0x5c5a54).into()
}

pub fn red() -> Hsla {
    rgb(RED).into()
}

pub fn green() -> Hsla {
    rgb(0x5fd75f).into()
}

pub fn yellow() -> Hsla {
    rgb(0xe3b341).into()
}

pub fn border() -> Hsla {
    rgb(0x2b2a27).into()
}

pub fn border_strong() -> Hsla {
    rgb(0x403d37).into()
}

pub fn border_active() -> Hsla {
    rgba(0xd8c8b088).into()
}

pub fn hairline() -> Pixels {
    px(1.)
}

pub fn lvl_info() -> Hsla {
    rgb(0xc9c3b6).into()
}
pub fn lvl_success() -> Hsla {
    rgb(0x5fd75f).into()
}
pub fn lvl_warn() -> Hsla {
    rgb(0xe3b341).into()
}
pub fn lvl_error() -> Hsla {
    rgb(0xff5f56).into()
}

pub fn text_micro() -> Pixels {
    px(10.)
}
pub fn text_small() -> Pixels {
    px(11.)
}
pub fn text_meta() -> Pixels {
    px(12.)
}
pub fn text_body() -> Pixels {
    px(13.)
}
pub fn text_title() -> Pixels {
    px(16.)
}

pub fn space_xs() -> Pixels {
    px(2.)
}
pub fn space_sm() -> Pixels {
    px(4.)
}
pub fn space_md() -> Pixels {
    px(8.)
}
pub fn space_lg() -> Pixels {
    px(12.)
}
pub fn space_xl() -> Pixels {
    px(16.)
}
