import { describe, expect, it } from 'vitest';
import { findAction, formatAccelerator, type KeyInput, withShortcut } from './shortcuts';

function key(partial: Partial<KeyInput> & Pick<KeyInput, 'key'>): KeyInput {
  return { code: '', ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...partial };
}

describe('shortcuts', () => {
  it('uses Control on Windows and Command on macOS', () => {
    expect(findAction(key({ key: 's', ctrlKey: true }), 'windows')).toBe('save');
    expect(findAction(key({ key: 's', ctrlKey: true }), 'macos')).toBeNull();
    expect(findAction(key({ key: 's', metaKey: true }), 'macos')).toBe('save');
  });

  it('needs the exact modifiers', () => {
    expect(findAction(key({ key: 'z', ctrlKey: true }), 'linux')).toBe('undo');
    expect(findAction(key({ key: 'Z', ctrlKey: true, shiftKey: true }), 'linux')).toBe('redo');
    expect(findAction(key({ key: 'y', ctrlKey: true }), 'windows')).toBe('redo');
    expect(findAction(key({ key: 'z' }), 'windows')).toBeNull();
  });

  it('matches screen digits by key position', () => {
    expect(findAction(key({ key: '&', code: 'Digit1', ctrlKey: true }), 'windows')).toBe(
      'screen:map',
    );
    expect(findAction(key({ key: '6', code: 'Digit6', metaKey: true }), 'macos')).toBe(
      'screen:finance',
    );
  });

  it('leaves full screen to the native menu on macOS', () => {
    expect(findAction(key({ key: 'F11' }), 'windows')).toBe('toggleFullscreen');
    expect(findAction(key({ key: 'F11' }), 'macos')).toBeNull();
  });

  it('formats shortcuts in each platform style', () => {
    expect(formatAccelerator('CmdOrCtrl+Shift+Z', 'macos')).toBe('⇧⌘Z');
    expect(formatAccelerator('CmdOrCtrl+Shift+Z', 'windows')).toBe('Ctrl+Shift+Z');
    expect(formatAccelerator('CmdOrCtrl+Enter', 'macos')).toBe('⌘↩');
    expect(withShortcut('Undo', 'undo', 'linux')).toBe('Undo (Ctrl+Z)');
    expect(withShortcut('Full screen', 'toggleFullscreen', 'macos')).toBe('Full screen');
  });
});
