import type { Platform } from '../bindings/Platform';
import type { GameScreen } from '../stores/uiStore';

/** Something the player can trigger from a keyboard shortcut or the native menu. */
export type AppAction =
  'save' | 'undo' | 'redo' | 'endTurn' | 'toggleFullscreen' | `screen:${GameScreen}`;

/** The modifier keys and key of a keyboard event, as {@link matchesAccelerator} reads them. */
export type KeyInput = Pick<
  KeyboardEvent,
  'key' | 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'
>;

/** Screens in navigation order; `CmdOrCtrl+1` opens the first. */
export const SCREEN_ORDER: readonly GameScreen[] = [
  'map',
  'routes',
  'fleet',
  'schedule',
  'report',
  'finance',
];

/**
 * Accelerators of each action, in Tauri's accelerator syntax. The first one
 * is shown in tooltips and menus.
 *
 * @remarks
 * `CmdOrCtrl` is Command on macOS and Control elsewhere, following each
 * platform's convention. Full screen has no entry on macOS because the
 * native View menu provides it (Control-Command-F).
 */
export function acceleratorsFor(action: AppAction, platform: Platform): string[] {
  const isMac = platform === 'macos';
  switch (action) {
    case 'save':
      return ['CmdOrCtrl+S'];
    case 'undo':
      return ['CmdOrCtrl+Z'];
    case 'redo':
      return isMac ? ['CmdOrCtrl+Shift+Z'] : ['Ctrl+Y', 'CmdOrCtrl+Shift+Z'];
    case 'endTurn':
      return ['CmdOrCtrl+Enter'];
    case 'toggleFullscreen':
      return isMac ? [] : ['F11'];
    default: {
      const index = SCREEN_ORDER.indexOf(action.slice('screen:'.length) as GameScreen);
      return index < 0 ? [] : [`CmdOrCtrl+${index + 1}`];
    }
  }
}

/** Every action, for lookups by key. */
const ALL_ACTIONS: readonly AppAction[] = [
  'save',
  'undo',
  'redo',
  'endTurn',
  'toggleFullscreen',
  ...SCREEN_ORDER.map((screen) => `screen:${screen}` as const),
];

type ParsedAccelerator = {
  ctrl: boolean;
  meta: boolean;
  shift: boolean;
  alt: boolean;
  key: string;
};

function parseAccelerator(accelerator: string, platform: Platform): ParsedAccelerator {
  const parts = accelerator.split('+').map((part) => part.trim());
  const key = parts.pop() ?? '';
  const modifiers = new Set(parts.map((part) => part.toLowerCase()));
  const isCmdOrCtrl = modifiers.has('cmdorctrl');
  return {
    ctrl: modifiers.has('ctrl') || (isCmdOrCtrl && platform !== 'macos'),
    meta: modifiers.has('cmd') || (isCmdOrCtrl && platform === 'macos'),
    shift: modifiers.has('shift'),
    alt: modifiers.has('alt'),
    key,
  };
}

/** Compares the key part of an accelerator with an event, independent of keyboard layout for digits. */
function matchesKey(key: string, input: KeyInput): boolean {
  if (/^[0-9]$/.test(key)) {
    return input.code === `Digit${key}` || input.code === `Numpad${key}`;
  }
  if (/^[A-Za-z]$/.test(key)) {
    return input.key.toLowerCase() === key.toLowerCase();
  }
  if (key === 'Enter') {
    return input.key === 'Enter';
  }
  return input.key === key;
}

/**
 * Tells whether a keyboard event matches an accelerator exactly (no extra modifiers).
 *
 * @param input - The keyboard event.
 * @param accelerator - For example `CmdOrCtrl+Shift+Z`.
 * @param platform - Decides what `CmdOrCtrl` means.
 */
export function matchesAccelerator(
  input: KeyInput,
  accelerator: string,
  platform: Platform,
): boolean {
  const wanted = parseAccelerator(accelerator, platform);
  return (
    input.ctrlKey === wanted.ctrl &&
    input.metaKey === wanted.meta &&
    input.shiftKey === wanted.shift &&
    input.altKey === wanted.alt &&
    matchesKey(wanted.key, input)
  );
}

/**
 * Finds the action a keyboard event triggers.
 *
 * @returns The action, or `null` if the event is no shortcut.
 */
export function findAction(input: KeyInput, platform: Platform): AppAction | null {
  return (
    ALL_ACTIONS.find((action) =>
      acceleratorsFor(action, platform).some((accelerator) =>
        matchesAccelerator(input, accelerator, platform),
      ),
    ) ?? null
  );
}

/** Symbols macOS uses for modifiers, in its canonical order. */
const MAC_SYMBOLS: [keyof Omit<ParsedAccelerator, 'key'>, string][] = [
  ['ctrl', '⌃'],
  ['alt', '⌥'],
  ['shift', '⇧'],
  ['meta', '⌘'],
];

/** Names other platforms use for modifiers, in their usual order. */
const PC_NAMES: [keyof Omit<ParsedAccelerator, 'key'>, string][] = [
  ['ctrl', 'Ctrl'],
  ['alt', 'Alt'],
  ['shift', 'Shift'],
  ['meta', 'Win'],
];

/**
 * Writes an accelerator the way the platform shows shortcuts: `⇧⌘Z` on
 * macOS, `Ctrl+Shift+Z` elsewhere.
 */
export function formatAccelerator(accelerator: string, platform: Platform): string {
  const parsed = parseAccelerator(accelerator, platform);
  if (platform === 'macos') {
    const key = parsed.key === 'Enter' ? '↩' : parsed.key.toUpperCase();
    return MAC_SYMBOLS.filter(([flag]) => parsed[flag])
      .map(([, symbol]) => symbol)
      .join('')
      .concat(key);
  }
  const key = parsed.key.length === 1 ? parsed.key.toUpperCase() : parsed.key;
  return [...PC_NAMES.filter(([flag]) => parsed[flag]).map(([, name]) => name), key].join('+');
}

/**
 * Appends an action's shortcut to a label, for tooltips: `Undo (Ctrl+Z)`.
 *
 * @returns The label alone if the action has no shortcut on this platform.
 */
export function withShortcut(label: string, action: AppAction, platform: Platform): string {
  const [accelerator] = acceleratorsFor(action, platform);
  return accelerator ? `${label} (${formatAccelerator(accelerator, platform)})` : label;
}
