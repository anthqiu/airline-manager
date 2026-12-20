import { create } from 'zustand';
import type { Platform } from '../bindings/Platform';
import type { ShellInfo } from '../bindings/ShellInfo';

/** Guesses the platform from the user agent, for when the native shell cannot be asked. */
function guessPlatform(): Platform {
  const agent = typeof navigator === 'undefined' ? '' : navigator.userAgent;
  if (/Mac OS X|Macintosh/.test(agent)) {
    return 'macos';
  }
  return /Windows/.test(agent) ? 'windows' : 'linux';
}

/** Shell setup assumed until the native shell answers: no material, no overlay, own accent. */
export const FALLBACK_SHELL: ShellInfo = {
  platform: guessPlatform(),
  windowMaterial: 'none',
  overlayTitleBar: false,
  accent: null,
};

/** UI-side copy of how the native window is set up. It does not change while the app runs. */
export type ShellState = {
  /** The native shell's setup. */
  shell: ShellInfo;
  /** Replaces the setup, once at start-up. */
  setShell: (shell: ShellInfo) => void;
};

/** Store of {@link ShellState}. */
export const useShellStore = create<ShellState>()((set) => ({
  shell: FALLBACK_SHELL,
  setShell: (shell) => set({ shell }),
}));
