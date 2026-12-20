import type { Platform } from '../bindings/Platform';

/** The modifier keys and key of a keyboard event, as {@link matchesShortcut} reads them. */
export type KeyInput = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/**
 * Tells whether a keyboard event matches a shortcut exactly (no extra modifiers).
 *
 * @param input - The keyboard event.
 * @param shortcut - Modifiers and one key joined with `+`, e.g. `CmdOrCtrl+Shift+R`.
 *   `CmdOrCtrl` is Command on macOS and Control elsewhere.
 * @param platform - Decides what `CmdOrCtrl` means.
 */
export function matchesShortcut(input: KeyInput, shortcut: string, platform: Platform): boolean {
  const parts = shortcut.split('+');
  const key = parts.pop() ?? '';
  const isCmdOrCtrl = parts.includes('CmdOrCtrl');
  const isMac = platform === 'macos';
  return (
    input.ctrlKey === (isCmdOrCtrl && !isMac) &&
    input.metaKey === (isCmdOrCtrl && isMac) &&
    input.shiftKey === parts.includes('Shift') &&
    input.altKey === parts.includes('Alt') &&
    input.key.toLowerCase() === key.toLowerCase()
  );
}

/**
 * Browser shortcuts that make no sense in a desktop game: reload, print,
 * find in page, view source, caret browsing and history navigation.
 *
 * @remarks
 * On Windows, Tauri also turns WebView2's browser accelerator keys off
 * (`src-tauri/src/native.rs`); this list covers WebKit on macOS and Linux and
 * anything WebView2 still lets through.
 */
const BROWSER_SHORTCUTS = [
  'F5',
  'CmdOrCtrl+R',
  'CmdOrCtrl+Shift+R',
  'CmdOrCtrl+P',
  'CmdOrCtrl+F',
  'CmdOrCtrl+G',
  'CmdOrCtrl+Shift+G',
  'CmdOrCtrl+U',
  'F3',
  'F7',
  'Alt+ArrowLeft',
  'Alt+ArrowRight',
  'CmdOrCtrl+[',
  'CmdOrCtrl+]',
];

/** Shortcuts kept in development builds, so the page can still be reloaded and inspected. */
const DEV_SHORTCUTS = new Set(['F5', 'CmdOrCtrl+R', 'CmdOrCtrl+Shift+R']);

/**
 * Tells whether an element takes text input, where the browser's own
 * editing behaviour (context menu, selection, undo) must stay.
 */
export function isTextEditable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  if (target.isContentEditable || target instanceof HTMLTextAreaElement) {
    return true;
  }
  if (target instanceof HTMLInputElement) {
    return !['button', 'checkbox', 'radio', 'range', 'submit', 'reset', 'color', 'file'].includes(
      target.type,
    );
  }
  return false;
}

/** Options of {@link installWebviewGuards}. */
export type WebviewGuardOptions = {
  /** The platform, which decides what `CmdOrCtrl` means. */
  platform: Platform;
  /** Development build: keep the context menu (Inspect) and reload. */
  isDev: boolean;
};

/**
 * Removes behaviour that gives the web view away as a browser: the page
 * context menu, dragging images and links out of the window, and browser
 * shortcuts. Text fields keep their context menu (cut, copy, paste).
 *
 * @returns A function that removes the listeners again.
 */
export function installWebviewGuards({ platform, isDev }: WebviewGuardOptions): () => void {
  const blocked = BROWSER_SHORTCUTS.filter((shortcut) => !isDev || !DEV_SHORTCUTS.has(shortcut));

  const handleContextMenu = (event: MouseEvent) => {
    if (!isDev && !isTextEditable(event.target)) {
      event.preventDefault();
    }
  };
  const handleDragStart = (event: DragEvent) => {
    if (event.target instanceof HTMLImageElement || event.target instanceof HTMLAnchorElement) {
      event.preventDefault();
    }
  };
  const handleKeyDown = (event: KeyboardEvent) => {
    if (blocked.some((shortcut) => matchesShortcut(event, shortcut, platform))) {
      event.preventDefault();
    }
  };

  window.addEventListener('contextmenu', handleContextMenu);
  window.addEventListener('dragstart', handleDragStart);
  window.addEventListener('keydown', handleKeyDown, { capture: true });
  return () => {
    window.removeEventListener('contextmenu', handleContextMenu);
    window.removeEventListener('dragstart', handleDragStart);
    window.removeEventListener('keydown', handleKeyDown, { capture: true });
  };
}
