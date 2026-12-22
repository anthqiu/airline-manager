/** Local storage key that remembers that the player has seen the quick tour. */
const TOUR_SEEN_KEY = 'airline-manager.tour-seen';

/** Whether the player finished or skipped the quick tour on this computer. */
export function hasSeenTour(): boolean {
  try {
    return window.localStorage.getItem(TOUR_SEEN_KEY) !== null;
  } catch {
    // Storage can be unavailable; offering the tour again does no harm.
    return false;
  }
}

/** Remembers that the tour was finished or skipped, so new games stop offering it by default. */
export function rememberTourSeen(): void {
  try {
    window.localStorage.setItem(TOUR_SEEN_KEY, '1');
  } catch {
    // Not remembered when storage is unavailable.
  }
}
