# Native shell: making the Tauri window feel like a desktop app

The game runs in a web view, but its window should behave like a native
desktop application and not like a browser tab. This note lists what the
shell does, where the code lives and which dependencies it brought in.

The game keeps its own dark visual identity on every platform; this work
covers the window itself and removes browser behaviour, nothing else.

## Window

| Area | Windows | macOS | Linux | Code |
| --- | --- | --- | --- | --- |
| No white flash at start | Window starts hidden and is shown when the page has loaded (fallback after 4 s) | same | same | `src-tauri/src/native.rs` |
| Window backdrop | Mica on Windows 11, tinted dark by the page; opaque on Windows 10 | none (see below) | none | `native.rs`, `styles.css` (`has-window-material`) |
| Title bar | Native, dark | Transparent overlay title bar keeping the traffic lights; the top bar (and a strip on the start screen) is the drag region | Native, dark where the WM supports it | `native.rs`, `TopBar.tsx`, `App.tsx` (`has-overlay-title-bar`) |
| Scroll bars | Fluent overlay scroll bars (WebView2 125+) | system | system | `native.rs` |
| Browser keys | WebView2 accelerator keys off | page guards | page guards | `native.rs`, `services/webviewGuards.ts` |
| Size and position | Remembered between runs | same | same | `tauri-plugin-window-state` in `lib.rs` |

The window is created in Rust, not in `tauri.conf.json`, because its options
differ per platform; `app.windows` in the config is empty. The `get_shell_info`
query tells the UI the platform, whether Mica was applied and whether the
title bar overlays the page; `services/shellAppearance.ts` turns that into
classes on `<html>`.

## Browser behaviour that is switched off

- The page context menu (text fields keep cut, copy and paste).
- Selecting interface text by dragging; inputs and values meant to be copied
  (such as the determinism hash) stay selectable.
- Dragging images and links out of the window.
- Reload, print, find, view source, caret browsing and history navigation keys.
  Development builds keep reload and the context menu (Inspect).
- Page zoom (already off by default in Tauri 2).
- Hand cursors on buttons, overscroll bounce and focus rings after mouse clicks.

## Decisions

- **No vibrancy on macOS.** A transparent window on macOS needs Tauri's
  `macos-private-api` feature, and Apple rejects apps that use private APIs
  from the Mac App Store, which is one of our stores. The overlay title bar
  needs no private API.
- **No redirection bitmap on Windows.** A transparent window normally keeps a
  GDI bitmap underneath the web view. It held white pixels at an earlier window
  size, which showed through the start screen as a pale rectangle after a
  resize. WebView2 does not draw through that bitmap, so the window is created
  without it (`no_redirection_bitmap`).
- **No Acrylic on Windows 10.** Acrylic makes resizing and dragging the
  window lag on Windows 10; the window stays opaque there.
- **Dark tint over Mica.** With a light Windows theme, Windows draws the
  light Mica variant even when the window asks for dark, so the page lays a
  dark tint over it to keep the game's contrast.

## Dependencies added

| Dependency | Where | Purpose | License |
| --- | --- | --- | --- |
| `tauri-plugin-window-state` | src-tauri | Remember window size, position and maximised state | MIT or Apache-2.0 |
| `window-vibrancy` | src-tauri (Windows only) | Apply Mica and report whether it worked (Tauri's own `set_effects` hides failures, so Windows 10 could not be detected) | MIT or Apache-2.0 |

Both are compatible with GPL-3.0. The window permissions used by drag
regions are granted in `src-tauri/capabilities/default.json`.
