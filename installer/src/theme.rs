//! Couleurs et polices de Zanryo Desktop (app/src/app.css), reprises telles quelles.
use gpui::{Hsla, Rgba, rgb, rgba};

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn ca(hex_with_alpha: u32) -> Hsla {
    let color: Rgba = rgba(hex_with_alpha);
    color.into()
}

pub const BG: u32 = 0x0b0c10;
pub const RAIL: u32 = 0x101116;
pub const SURFACE: u32 = 0x191a21;
pub const SURFACE_2: u32 = 0x20212a;
pub const FIELD: u32 = 0x0f1014;
pub const LINE: u32 = 0x2c2d36;
pub const LINE_2: u32 = 0x3f404c;
pub const TEXT: u32 = 0xf2eff3;
pub const TEXT_2: u32 = 0xb9b6c0;
pub const TEXT_3: u32 = 0x9794a1;
pub const ACCENT: u32 = 0xc68aac;
pub const ACCENT_HI: u32 = 0xd6a0be;
pub const ACCENT_INK: u32 = 0x1b1018;
pub const OK: u32 = 0x52c48b;
pub const BAD: u32 = 0xf0555e;

pub const FONT_UI: &str = "Segoe UI Variable Text";
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
