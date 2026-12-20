//! Native look and feel of the desktop window.
//!
//! The main window is created here rather than in `tauri.conf.json` because
//! its options differ per platform (see `docs/native-shell.md`):
//!
//! * It starts hidden and is shown once the page has loaded, so the player
//!   never sees a blank web view flash.
//! * Windows 11 gets the Mica backdrop behind the window; the UI then makes
//!   its chrome (top bar, navigation) translucent. Windows 10 and older keep
//!   an opaque window.
//! * macOS gets a transparent title bar that keeps the traffic lights; the UI
//!   leaves room for them and marks its own drag regions. Vibrancy is not used
//!   there: it needs Tauri's `macos-private-api`, which the Mac App Store rejects.
//! * Browser accelerator keys (reload, find, print) are switched off on Windows.
//!
//! [`ShellInfo`] tells the UI which of these took effect, together with the
//! system accent colour. Nothing here touches game state.

use std::time::Duration;

use serde::Serialize;
use tauri::webview::PageLoadEvent;
use tauri::{App, Manager, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use ts_rs::TS;

/// Label of the main window; `capabilities/default.json` grants permissions to it.
pub const MAIN_WINDOW: &str = "main";

/// Longest wait for the page to load before the window is shown anyway, so a
/// page that fails to load still shows its error instead of no window at all.
const SHOW_FALLBACK: Duration = Duration::from_secs(4);

/// Background behind the page while it loads; matches `--app-background` in
/// `ui/src/styles.css`.
#[cfg(not(target_os = "windows"))]
const LOADING_BACKGROUND: tauri::window::Color = tauri::window::Color(0x0b, 0x16, 0x22, 0xff);

/// Operating system family, for platform conventions in the UI (shortcut
/// labels, menu bar, title bar layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    /// Microsoft Windows.
    Windows,
    /// Apple macOS.
    Macos,
    /// Linux and other Unix-like desktops.
    Linux,
}

impl Platform {
    /// The platform this binary was built for.
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Linux
        }
    }
}

/// System material drawn behind the window's transparent areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum WindowMaterial {
    /// No material: the page paints an opaque background.
    None,
    /// Windows 11 Mica, dark variant.
    Mica,
}

/// An sRGB colour with 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Rgb {
    /// Red, 0-255.
    pub r: u8,
    /// Green, 0-255.
    pub g: u8,
    /// Blue, 0-255.
    pub b: u8,
}

/// How the native shell is set up, as the UI needs to know it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ShellInfo {
    /// The operating system family.
    pub platform: Platform,
    /// Material behind the window, if one was applied.
    pub window_material: WindowMaterial,
    /// Whether the page extends under a transparent title bar (macOS), so the
    /// UI must leave room for the window buttons and mark drag regions.
    pub overlay_title_bar: bool,
    /// The user's system accent colour, tuned for a dark interface, or `None`
    /// where the platform has none (Linux) or it could not be read.
    pub accent: Option<Rgb>,
}

/// Creates the main window with the platform's native options and returns
/// what the UI needs to know about them.
///
/// # Errors
/// Any error from building the window.
pub fn create_main_window(app: &App) -> tauri::Result<ShellInfo> {
    let builder = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
        .title("Airline Manager")
        .inner_size(1280.0, 800.0)
        .min_inner_size(960.0, 600.0)
        .theme(Some(Theme::Dark))
        .visible(false)
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished {
                reveal(&window);
            }
        });

    #[cfg(target_os = "windows")]
    let builder = builder
        .transparent(true)
        .browser_accelerator_keys(false)
        .scroll_bar_style(tauri::webview::ScrollBarStyle::FluentOverlay);

    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .background_color(LOADING_BACKGROUND);

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let builder = builder.background_color(LOADING_BACKGROUND);

    let window = builder.build()?;
    let window_material = apply_material(&window);

    let fallback = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_FALLBACK);
        reveal(&fallback);
    });

    Ok(ShellInfo {
        platform: Platform::current(),
        window_material,
        overlay_title_bar: cfg!(target_os = "macos"),
        accent: accent_color(),
    })
}

/// Shows and focuses the window the first time; later calls do nothing.
fn reveal(window: &WebviewWindow) {
    if window.is_visible().unwrap_or(true) {
        return;
    }
    if let Err(error) = window.show().and_then(|()| window.set_focus()) {
        tracing::warn!(%error, "could not show the main window");
    }
}

/// Applies Mica on Windows 11. Older Windows and other platforms get none.
#[cfg(target_os = "windows")]
fn apply_material(window: &WebviewWindow) -> WindowMaterial {
    match window_vibrancy::apply_mica(window, Some(true)) {
        Ok(()) => WindowMaterial::Mica,
        Err(error) => {
            tracing::info!(%error, "Mica is not available; using an opaque window");
            WindowMaterial::None
        }
    }
}

/// Applies no material: see the module docs for why macOS has no vibrancy.
#[cfg(not(target_os = "windows"))]
fn apply_material(_window: &WebviewWindow) -> WindowMaterial {
    WindowMaterial::None
}

/// Reads the Windows accent palette. Windows' own dark theme fills accent
/// controls with the "Light 2" shade, so that is the one returned; the plain
/// accent colour is the fallback.
#[cfg(target_os = "windows")]
fn accent_color() -> Option<Rgb> {
    /// Byte offset of "Light 2" in `AccentPalette` (eight RGBA entries,
    /// lightest first).
    const LIGHT_2_OFFSET: usize = 4;
    let user = windows_registry::CURRENT_USER;
    let palette = user
        .open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent")
        .and_then(|key| key.get_bytes("AccentPalette"))
        .ok()
        .and_then(|bytes| {
            let shade = bytes.get(LIGHT_2_OFFSET..LIGHT_2_OFFSET + 3)?;
            Some(Rgb {
                r: shade[0],
                g: shade[1],
                b: shade[2],
            })
        });
    palette.or_else(|| {
        // DWM stores the accent as 0xAABBGGRR.
        let abgr = user
            .open(r"Software\Microsoft\Windows\DWM")
            .and_then(|key| key.get_u32("AccentColor"))
            .ok()?;
        let [r, g, b, _] = abgr.to_le_bytes();
        Some(Rgb { r, g, b })
    })
}

/// Reads `NSColor.controlAccentColor` in sRGB.
#[cfg(target_os = "macos")]
fn accent_color() -> Option<Rgb> {
    use objc2_app_kit::{NSColor, NSColorSpace};
    let color = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(Rgb {
        r: channel(color.redComponent()),
        g: channel(color.greenComponent()),
        b: channel(color.blueComponent()),
    })
}

/// Linux desktops have no common accent colour API; the UI keeps its own.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn accent_color() -> Option<Rgb> {
    None
}

/// Returns how the native shell is set up.
#[tauri::command]
pub fn get_shell_info(app: tauri::AppHandle) -> Option<ShellInfo> {
    app.try_state::<ShellInfo>().map(|info| info.inner().clone())
}
