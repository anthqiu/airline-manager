# Native shell: making the Tauri window feel like a desktop app

The game runs in a web view, but it should look and behave like a native
desktop application on each platform. This note lists what the shell does,
where the code lives and which dependencies it brought in.

It is a game, so it keeps its own dark visual identity (dark map, dark
panels) on every platform instead of copying each OS's control styles. The
native touches are the ones players notice when they are missing: window
chrome, the menu bar, shortcuts, dialogs, notifications and the absence of
browser behaviour.

## What the shell does

| Area | Windows | macOS | Linux | Code |
| --- | --- | --- | --- | --- |
| No white flash at start | Window starts hidden, shown when the page has loaded (fallback after 4 s) | same | same | `src-tauri/src/native.rs` |
| Window backdrop | Mica (dark) on Windows 11; opaque on Windows 10 | none (see below) | none | `native.rs`, `styles.css` (`has-window-material`) |
| Title bar | Native, dark | Transparent overlay title bar keeping the traffic lights; the top bar is the drag region | Native, dark where the WM supports it | `native.rs`, `TopBar.tsx`, `App.tsx` (`has-overlay-title-bar`) |
| Accent colour | Read from the registry (`AccentPalette`, "Light 2" shade, as the Windows dark theme uses) | `NSColor.controlAccentColor` | The game's own blue | `native.rs`, `utils/accentColor.ts` |
| Scroll bars | Fluent overlay scroll bars (WebView2 125+) | system | system | `native.rs` |
| Menu bar | none (games have none) | Full menu bar: app, Game, Edit, View, Window, localised | none | `services/appMenu.ts` |
| Shortcuts | `Ctrl` based, handled in the page | `⌘` based, handled by the menu bar | `Ctrl` based | `services/shortcuts.ts`, `hooks/useAppShortcuts.ts` |
| Browser behaviour | WebView2 accelerator keys off; page guards | page guards | page guards | `native.rs`, `services/webviewGuards.ts` |
| Window size and position | Remembered between runs | same | same | `tauri-plugin-window-state` in `lib.rs` |
| File dialogs | Native (export and import saves) | same, which also grants the sandboxed App Store build access to the picked file | same (GTK portal) | `features/start/SaveList.tsx` |
| Confirmations | Native message box (delete save) | same | same | `SaveList.tsx` |
| Notifications | When a month finishes while the window is in the background | same | same | `services/notify.ts` |

### Shortcuts

| Action | Windows / Linux | macOS |
| --- | --- | --- |
| Save | Ctrl+S | ⌘S |
| Undo / redo a queued change | Ctrl+Z / Ctrl+Y, Ctrl+Shift+Z | ⌘Z / ⇧⌘Z |
| End month | Ctrl+Enter | ⌘↩ |
| Screens (map … finance) | Ctrl+1 … Ctrl+6 | ⌘1 … ⌘6 |
| Full screen | F11 | ⌃⌘F (View menu) |

In text fields, undo and redo act on the text, as in any native app.
Shortcuts appear in the tooltips of the matching buttons, written the way
each platform writes them.

### Browser behaviour that is switched off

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
- **No Acrylic on Windows 10.** Acrylic makes resizing and dragging the
  window lag on Windows 10; the window stays opaque there.
- **Dark only for now.** The game's identity (map style, chart colours,
  route colours) is designed for dark. The native chrome is forced to dark to
  match. A light theme that follows the system setting can come with the
  options screen.
- **No native UI kit (Fluent UI, etc.).** Platform control kits would make the
  game look like a settings app, and differently on each OS. The game keeps
  one look; native behaviour comes from the points above.
- **The window is created in Rust**, not in `tauri.conf.json`, because its
  options differ per platform. `app.windows` in the config is empty.

## Dependencies added

| Dependency | Where | Purpose | License |
| --- | --- | --- | --- |
| `tauri-plugin-dialog` / `@tauri-apps/plugin-dialog` | src-tauri, ui | Native open/save dialogs and message boxes | MIT or Apache-2.0 |
| `tauri-plugin-notification` / `@tauri-apps/plugin-notification` | src-tauri, ui | System notifications | MIT or Apache-2.0 |
| `tauri-plugin-window-state` | src-tauri | Remember window size and position | MIT or Apache-2.0 |
| `window-vibrancy` | src-tauri (Windows only) | Apply Mica and report whether it worked (Tauri's own `set_effects` hides failures, so Windows 10 could not be detected) | MIT or Apache-2.0 |
| `windows-registry` | src-tauri (Windows only) | Read the accent colour without `unsafe` code | MIT or Apache-2.0 |
| `objc2-app-kit` | src-tauri (macOS only) | Read `NSColor.controlAccentColor` | MIT or Apache-2.0 or Zlib |

All are compatible with GPL-3.0. Permissions for the plugins and window
actions are granted in `src-tauri/capabilities/default.json`.
