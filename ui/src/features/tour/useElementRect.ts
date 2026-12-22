import { useEffect, useState } from 'react';

/** How often the outlined element's position is checked. Unit: milliseconds. */
const POLL_MS = 200;

/** Position of an element in the window. Unit: CSS pixels. */
export type ElementRect = { left: number; top: number; width: number; height: number };

/**
 * Follows the position of the element with a `data-tour` value.
 *
 * @remarks
 * Polls, because the element can appear late (its screen is still loading)
 * and move for many reasons (resize, scrolling, wrapped toolbars).
 *
 * @param target - The `data-tour` value.
 * @returns The position, or `null` while there is no such element.
 */
export function useElementRect(target: string): ElementRect | null {
  const [rect, setRect] = useState<ElementRect | null>(null);
  useEffect(() => {
    const measure = () => {
      const element = document.querySelector(`[data-tour="${target}"]`);
      const next = element?.getBoundingClientRect();
      setRect((old) => {
        if (!next) {
          return null;
        }
        const { left, top, width, height } = next;
        return old &&
          old.left === left &&
          old.top === top &&
          old.width === width &&
          old.height === height
          ? old
          : { left, top, width, height };
      });
    };
    measure();
    const timer = window.setInterval(measure, POLL_MS);
    return () => window.clearInterval(timer);
  }, [target]);
  return rect;
}
