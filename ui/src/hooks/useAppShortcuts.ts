import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect } from 'react';
import { registerAppActions, runAppAction } from '../services/appActions';
import { findAction } from '../services/shortcuts';
import { isTextEditable } from '../services/webviewGuards';
import { useShellStore } from '../stores/shellStore';

/**
 * Wires keyboard shortcuts to app actions and provides the window-level
 * actions (full screen). Mount once, at the root.
 *
 * @remarks
 * On macOS the native menu owns the shortcuts (its key equivalents fire
 * before the page sees the key), so no key listener is installed there.
 * In text fields, undo and redo stay with the field.
 */
export function useAppShortcuts(): void {
  const platform = useShellStore((s) => s.shell.platform);

  useEffect(
    () =>
      registerAppActions({
        toggleFullscreen: () => {
          const window = getCurrentWindow();
          void window.isFullscreen().then((isFullscreen) => window.setFullscreen(!isFullscreen));
        },
      }),
    [],
  );

  useEffect(() => {
    if (platform === 'macos') {
      return;
    }
    const handleKeyDown = (event: KeyboardEvent) => {
      const action = findAction(event, platform);
      if (!action || event.repeat) {
        return;
      }
      if ((action === 'undo' || action === 'redo') && isTextEditable(event.target)) {
        return;
      }
      if (runAppAction(action)) {
        event.preventDefault();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [platform]);
}
