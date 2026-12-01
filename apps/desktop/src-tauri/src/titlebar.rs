//! The native title bar in the app's own colours, light or dark with the
//! system theme, so the window reads as one surface.
//!
//! - **Windows 11:** the caption and its text are coloured through DWM.
//!   Windows 10 does not know these attributes and keeps its title bar.
//! - **macOS:** the title bar is transparent (`titleBarStyle` in
//!   tauri.conf.json) over the window's background colour, set here.
//! - **Linux:** the title bar follows the GTK theme; the background colour
//!   only shows before the page is drawn.

use tauri::{Runtime, Theme, Window};

/// Background and text, as `--bg` and `--ink` in src/style.css.
struct Colours {
    background: [u8; 3],
    /// Only Windows colours the title text.
    #[cfg_attr(not(windows), allow(dead_code))]
    text: [u8; 3],
}

const LIGHT: Colours = Colours {
    background: [0xee, 0xf1, 0xf5],
    text: [0x1c, 0x24, 0x30],
};

const DARK: Colours = Colours {
    background: [0x1a, 0x1f, 0x27],
    text: [0xe6, 0xeb, 0xf1],
};

fn colours(theme: Theme) -> &'static Colours {
    if matches!(theme, Theme::Dark) {
        &DARK
    } else {
        &LIGHT
    }
}

/// Colour the window's title bar for `theme`. Failures leave the system's
/// title bar as it is.
pub fn apply<R: Runtime>(window: &Window<R>, theme: Theme) {
    let c = colours(theme);
    let [r, g, b] = c.background;
    let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
    #[cfg(windows)]
    caption(window, c);
}

#[cfg(windows)]
fn caption<R: Runtime>(window: &Window<R>, c: &Colours) {
    use std::ffi::c_void;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;

    let Ok(hwnd) = window.hwnd() else { return };
    for (attribute, [r, g, b]) in [
        (DWMWA_CAPTION_COLOR, c.background),
        (DWMWA_TEXT_COLOR, c.text),
    ] {
        // COLORREF: 0x00BBGGRR.
        let colorref = u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
        // SAFETY: a live window handle and a 4-byte COLORREF, as documented
        // for these attributes. An error (Windows 10) changes nothing.
        unsafe {
            DwmSetWindowAttribute(
                hwnd.0,
                attribute,
                (&colorref as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title bar and the page must not drift apart.
    #[test]
    fn colours_match_the_stylesheet() {
        let css = include_str!("../../src/style.css");
        let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let light = &css[css.find(":root {").unwrap()..];
        let dark = &css[css.find("@media (prefers-color-scheme: dark)").unwrap()..];
        for (block, c) in [(light, &LIGHT), (dark, &DARK)] {
            let block = &block[..block.find("  color-scheme:").unwrap()];
            assert!(block.contains(&format!("--bg: {};", hex(c.background))));
            assert!(block.contains(&format!("--ink: {};", hex(c.text))));
        }
    }
}
