//! Detección de tema del sistema y paletas de color claro/oscuro para egui.

use egui::Color32;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg: Color32,
    pub surface_bg: Color32,
    pub fg: Color32,
    pub muted_fg: Color32,
    pub link_fg: Color32,
    pub code_bg: Color32,
    pub code_header_bg: Color32,
    pub code_border: Color32,
    pub inline_code_fg: Color32,
    pub inline_code_bg: Color32,
    pub quote_bg: Color32,
    pub quote_bar: Color32,
    pub table_header_bg: Color32,
    pub table_row_even_bg: Color32,
    pub table_row_odd_bg: Color32,
    pub table_border: Color32,
    pub search_bg: Color32,
    pub search_current_bg: Color32,
    pub search_fg: Color32,
}

impl ThemePalette {
    pub fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(0x1e, 0x1f, 0x22),
            surface_bg: Color32::from_rgb(0x26, 0x28, 0x2c),
            fg: Color32::from_rgb(0xe8, 0xea, 0xed),
            muted_fg: Color32::from_rgb(0x9a, 0xa0, 0xa6),
            link_fg: Color32::from_rgb(0x8a, 0xb4, 0xf8),
            code_bg: Color32::from_rgb(0x28, 0x2a, 0x30),
            code_header_bg: Color32::from_rgb(0x32, 0x35, 0x3d),
            code_border: Color32::from_rgb(0x42, 0x46, 0x51),
            inline_code_fg: Color32::from_rgb(0x7d, 0xd3, 0xfc),
            inline_code_bg: Color32::from_rgb(0x2d, 0x32, 0x3b),
            quote_bg: Color32::from_rgb(0x25, 0x28, 0x2e),
            quote_bar: Color32::from_rgb(0x58, 0xa6, 0xff),
            table_header_bg: Color32::from_rgb(0x32, 0x36, 0x3f),
            table_row_even_bg: Color32::from_rgb(0x24, 0x26, 0x2b),
            table_row_odd_bg: Color32::from_rgb(0x2b, 0x2e, 0x34),
            table_border: Color32::from_rgb(0x48, 0x4d, 0x58),
            search_bg: Color32::from_rgb(0xff, 0xd5, 0x4f),
            search_current_bg: Color32::from_rgb(0xff, 0x98, 0x00),
            search_fg: Color32::from_rgb(0x11, 0x11, 0x11),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: Color32::from_rgb(0xff, 0xff, 0xff),
            surface_bg: Color32::from_rgb(0xf4, 0xf6, 0xf8),
            fg: Color32::from_rgb(0x1f, 0x23, 0x28),
            muted_fg: Color32::from_rgb(0x59, 0x63, 0x6e),
            link_fg: Color32::from_rgb(0x09, 0x69, 0xda),
            code_bg: Color32::from_rgb(0xf6, 0xf8, 0xfa),
            code_header_bg: Color32::from_rgb(0xe6, 0xea, 0xef),
            code_border: Color32::from_rgb(0xd0, 0xd7, 0xde),
            inline_code_fg: Color32::from_rgb(0x0f, 0x76, 0x6e),
            inline_code_bg: Color32::from_rgb(0xea, 0xef, 0xf5),
            quote_bg: Color32::from_rgb(0xf6, 0xf8, 0xfa),
            quote_bar: Color32::from_rgb(0x09, 0x69, 0xda),
            table_header_bg: Color32::from_rgb(0xe2, 0xe8, 0xf0),
            table_row_even_bg: Color32::from_rgb(0xff, 0xff, 0xff),
            table_row_odd_bg: Color32::from_rgb(0xf4, 0xf7, 0xfa),
            table_border: Color32::from_rgb(0xcb, 0xd5, 0xe1),
            search_bg: Color32::from_rgb(0xff, 0xd5, 0x4f),
            search_current_bg: Color32::from_rgb(0xff, 0x98, 0x00),
            search_fg: Color32::from_rgb(0x00, 0x00, 0x00),
        }
    }
}

pub fn apply_egui_theme(ctx: &egui::Context, dark_mode: bool) -> ThemePalette {
    let palette = if dark_mode {
        ThemePalette::dark()
    } else {
        ThemePalette::light()
    };

    let mut visuals = if dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.surface_bg;
    visuals.faint_bg_color = palette.table_row_odd_bg;
    visuals.extreme_bg_color = palette.code_bg;
    visuals.hyperlink_color = palette.link_fg;
    visuals.override_text_color = Some(palette.fg);

    ctx.set_visuals(visuals);
    palette
}

pub fn detect_system_dark_mode() -> bool {
    if cfg!(target_os = "windows") {
        is_dark_windows()
    } else if cfg!(target_os = "macos") {
        is_dark_macos()
    } else {
        is_dark_linux()
    }
}

fn is_dark_windows() -> bool {
    let output = Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .output();
    if let Ok(out) = output {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("0x0");
        }
    }
    false
}

fn is_dark_macos() -> bool {
    let output = Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output();
    if let Ok(out) = output {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("dark");
        }
    }
    false
}

pub fn is_dark_linux() -> bool {
    if let Ok(gtk_theme) = env::var("GTK_THEME") {
        if gtk_theme.to_lowercase().contains("dark") {
            return true;
        }
    }

    for key in ["color-scheme", "gtk-theme"] {
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", key])
            .output()
        {
            if out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .to_lowercase()
                    .contains("dark")
            {
                return true;
            }
        }
    }

    if let Ok(home) = env::var("HOME") {
        let kde_config = PathBuf::from(home).join(".config").join("kdeglobals");
        if let Ok(content) = fs::read_to_string(kde_config) {
            for line in content.lines() {
                let lower = line.to_lowercase();
                if (lower.contains("colorscheme") || lower.contains("lookandfeelpackage"))
                    && lower.contains("dark")
                {
                    return true;
                }
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_palettes_differ() {
        let dark = ThemePalette::dark();
        let light = ThemePalette::light();
        assert_ne!(dark.bg, light.bg);
        assert_ne!(dark.fg, light.fg);
    }
}
