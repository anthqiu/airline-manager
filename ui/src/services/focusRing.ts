/** Class on `<html>` while the player is moving focus with the keyboard. */
export const KEYBOARD_FOCUS_CLASS = 'is-keyboard-focus';

/**
 * Shows the focus ring only while the player navigates with the keyboard.
 *
 * @remarks
 * Browsers show a focus ring after a mouse click on drop-downs and inputs,
 * and Chromium draws it as a white ring with a black outer edge in a dark
 * page. `styles.css` hides every focus ring unless `<html>` has
 * {@link KEYBOARD_FOCUS_CLASS}, which this adds on Tab and removes on the
 * next pointer press.
 *
 * @param root - Usually `document.documentElement`.
 * @param target - Where to listen; the document by default.
 * @returns A function that removes the listeners.
 */
export function installFocusRing(
  root: HTMLElement,
  target: Pick<Document, 'addEventListener' | 'removeEventListener'> = document,
): () => void {
  const handleKeyDown = (event: Event) => {
    if ((event as KeyboardEvent).key === 'Tab') {
      root.classList.add(KEYBOARD_FOCUS_CLASS);
    }
  };
  const handlePointerDown = () => root.classList.remove(KEYBOARD_FOCUS_CLASS);
  target.addEventListener('keydown', handleKeyDown, true);
  target.addEventListener('pointerdown', handlePointerDown, true);
  return () => {
    target.removeEventListener('keydown', handleKeyDown, true);
    target.removeEventListener('pointerdown', handlePointerDown, true);
  };
}
