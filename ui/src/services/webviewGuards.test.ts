import { describe, expect, it } from 'vitest';
import { type KeyInput, matchesShortcut } from './webviewGuards';

function key(partial: Partial<KeyInput> & Pick<KeyInput, 'key'>): KeyInput {
  return { ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...partial };
}

describe('matchesShortcut', () => {
  it('reads CmdOrCtrl as Control on Windows and Command on macOS', () => {
    expect(matchesShortcut(key({ key: 'r', ctrlKey: true }), 'CmdOrCtrl+R', 'windows')).toBe(true);
    expect(matchesShortcut(key({ key: 'r', ctrlKey: true }), 'CmdOrCtrl+R', 'macos')).toBe(false);
    expect(matchesShortcut(key({ key: 'r', metaKey: true }), 'CmdOrCtrl+R', 'macos')).toBe(true);
  });

  it('needs the exact modifiers', () => {
    expect(
      matchesShortcut(key({ key: 'R', ctrlKey: true, shiftKey: true }), 'CmdOrCtrl+R', 'linux'),
    ).toBe(false);
    expect(matchesShortcut(key({ key: 'F5' }), 'F5', 'linux')).toBe(true);
    expect(
      matchesShortcut(key({ key: 'ArrowLeft', altKey: true }), 'Alt+ArrowLeft', 'windows'),
    ).toBe(true);
  });
});
