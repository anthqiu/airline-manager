import type { ShellInfo } from '../bindings/ShellInfo';
import { FALLBACK_SHELL, useShellStore } from '../stores/shellStore';
import { accentVariables } from '../utils/accentColor';
import { coreApi } from './coreApi';

/**
 * Asks the native shell how the window is set up, stores the answer and
 * applies it to the document.
 *
 * @remarks
 * Call once before the first render. Sets these classes on `<html>`, which
 * `styles.css` uses:
 * - `platform-windows`, `platform-macos` or `platform-linux`;
 * - `has-window-material` when a system material (Mica) shows through
 *   transparent areas;
 * - `has-overlay-title-bar` when the page runs under the macOS traffic lights.
 *
 * The accent CSS variables are set when the system reports an accent colour.
 * Failures fall back to the defaults: the look is a nicety, not a reason to stop.
 */
export async function initShellAppearance(): Promise<ShellInfo> {
  let shell = FALLBACK_SHELL;
  try {
    shell = (await coreApi.getShellInfo()) ?? FALLBACK_SHELL;
  } catch {
    // Keep the fallback; the window still works without native styling.
  }
  useShellStore.getState().setShell(shell);
  applyShellAppearance(shell, document.documentElement);
  return shell;
}

/**
 * Applies the shell setup to an element as classes and CSS variables.
 *
 * @param shell - The shell setup.
 * @param root - Usually `document.documentElement`.
 */
export function applyShellAppearance(shell: ShellInfo, root: HTMLElement): void {
  root.classList.add(`platform-${shell.platform}`);
  root.classList.toggle('has-window-material', shell.windowMaterial !== 'none');
  root.classList.toggle('has-overlay-title-bar', shell.overlayTitleBar);
  if (shell.accent) {
    for (const [name, value] of Object.entries(accentVariables(shell.accent))) {
      root.style.setProperty(name, value);
    }
  }
}
