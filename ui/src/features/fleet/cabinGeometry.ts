import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { Legroom } from '../../bindings/Legroom';

/** Rows of first, business and premium economy. */
export type PremiumRows = [number, number, number];

/** Economy legroom options in the order of the core's pitch list. */
export const LEGROOMS: Legroom[] = ['compact', 'standard', 'spacious'];

/**
 * Seat pitch of each class on a type for an economy legroom, as the core
 * reports it in the catalogue.
 *
 * @param type - The aircraft type.
 * @param legroom - The economy legroom.
 * @returns Pitches of first, business, premium economy and economy. Unit: inches.
 */
export function cabinPitches(type: AircraftTypeInfo, legroom: Legroom): number[] {
  return [
    type.pitchIn[0],
    type.pitchIn[1],
    type.pitchIn[2],
    type.economyPitchIn[LEGROOMS.indexOf(legroom)],
  ];
}

/**
 * The premium classes a type may have: narrow bodies have no first class.
 *
 * @returns Class indices in the core's order.
 */
export function premiumClasses(type: AircraftTypeInfo): number[] {
  return type.body === 'wide' ? [0, 1, 2] : [1, 2];
}

/**
 * Turns a dragged slider thumb into premium rows.
 *
 * @remarks
 * This only maps a position on the track to whole rows for the editor; the
 * core checks the layout and fills economy (see `get_cabin_preview`).
 * The thumb at the end of cabin \`index\` sets that cabin's rows, rounded to
 * whole rows; the cabins after it keep their rows. Dragging it left past the
 * start of the cabin shrinks the cabins before it instead. The premium
 * cabins never take more than the cabin length.
 *
 * @param type - The aircraft type.
 * @param legroom - The economy legroom (does not change premium pitches).
 * @param rows - The current premium rows.
 * @param index - The class whose end was dragged (0 first, 1 business, 2 premium economy).
 * @param position - Where the thumb is now, from the front of the cabin. Unit: inches.
 * @returns The new premium rows.
 */
export function moveBoundary(
  type: AircraftTypeInfo,
  legroom: Legroom,
  rows: PremiumRows,
  index: number,
  position: number,
): PremiumRows {
  const pitches = cabinPitches(type, legroom);
  const next: PremiumRows = [...rows];
  const target = Math.max(0, position);
  for (let i = index; i >= 0; i--) {
    let start = 0;
    for (let j = 0; j < i; j++) {
      start += next[j] * pitches[j];
    }
    if (target >= start || i === 0) {
      next[i] = Math.max(0, Math.round((target - start) / pitches[i]));
      break;
    }
    // Dragged before this cabin starts: empty it and move the end of the one before.
    next[i] = 0;
  }
  if (type.body !== 'wide') {
    next[0] = 0;
  }
  // Keep the premium cabins inside the cabin by trimming the dragged one.
  const used = () => next.reduce((sum, r, i) => sum + r * pitches[i], 0);
  while (used() > type.seatingLengthIn && next[index] > 0) {
    next[index] -= 1;
  }
  return next;
}
