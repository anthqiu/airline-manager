import { useEffect, useState } from 'react';

/**
 * Measures the browser's rendering frame rate.
 *
 * @param sampleMs - Length of each measurement window in milliseconds.
 * @returns Frames per second over the last window, or `null` before the first window ends.
 */
export function useFrameRate(sampleMs = 1000): number | null {
  const [fps, setFps] = useState<number | null>(null);

  useEffect(() => {
    let frames = 0;
    let windowStart = performance.now();
    let handle = 0;
    const tick = (now: number) => {
      frames += 1;
      if (now - windowStart >= sampleMs) {
        setFps(Math.round((frames * 1000) / (now - windowStart)));
        frames = 0;
        windowStart = now;
      }
      handle = requestAnimationFrame(tick);
    };
    handle = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(handle);
  }, [sampleMs]);

  return fps;
}
