// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { KEYBOARD_FOCUS_CLASS, installFocusRing } from './focusRing';

describe('installFocusRing', () => {
  it('turns the ring on with Tab and off with the next pointer press', () => {
    const root = document.createElement('html');
    const remove = installFocusRing(root, document);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'a' }));
    expect(root.classList.contains(KEYBOARD_FOCUS_CLASS)).toBe(false);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab' }));
    expect(root.classList.contains(KEYBOARD_FOCUS_CLASS)).toBe(true);
    document.dispatchEvent(new Event('pointerdown'));
    expect(root.classList.contains(KEYBOARD_FOCUS_CLASS)).toBe(false);
    remove();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab' }));
    expect(root.classList.contains(KEYBOARD_FOCUS_CLASS)).toBe(false);
  });
});
