import { create } from 'zustand';

/** Minutes in the weekly schedule, after which the flights repeat. */
export const WEEK_MINUTES = 7 * 24 * 60;

/** Playback speeds offered. Unit: schedule minutes per real second. */
export const FLIGHT_SPEEDS = [1, 5, 15, 60] as const;

/** Longest step one frame may advance, e.g. after the window was hidden. Unit: milliseconds. */
const MAX_FRAME_MS = 250;

/** The clock of the map's live flights. It only moves the display, never the game. */
export type FlightClockState = {
  /** Time shown. Unit: minutes from Monday 00:00 UTC, `0 <= minute < WEEK_MINUTES`, fractional. */
  minute: number;
  /** Whether time runs. */
  isPlaying: boolean;
  /** Playback speed. Unit: schedule minutes per real second. */
  speed: number;
  /** Jumps to a minute; values outside the week wrap. */
  setMinute: (minute: number) => void;
  /** Starts or stops the clock. */
  setPlaying: (isPlaying: boolean) => void;
  /** Changes the playback speed. */
  setSpeed: (speed: number) => void;
  /** Advances the clock by real time passed. Unit: milliseconds. */
  advance: (elapsedMs: number) => void;
};

/** Wraps a minute into the week. */
export function wrapWeek(minute: number): number {
  return ((minute % WEEK_MINUTES) + WEEK_MINUTES) % WEEK_MINUTES;
}

/** Store of {@link FlightClockState}; kept while another screen is open. */
export const useFlightClock = create<FlightClockState>()((set) => ({
  minute: 12 * 60,
  isPlaying: true,
  speed: 5,
  setMinute: (minute) => set({ minute: wrapWeek(minute) }),
  setPlaying: (isPlaying) => set({ isPlaying }),
  setSpeed: (speed) => set({ speed }),
  advance: (elapsedMs) =>
    set((state) => ({
      minute: wrapWeek(state.minute + (Math.min(elapsedMs, MAX_FRAME_MS) / 1000) * state.speed),
    })),
}));
