import { describe, expect, it } from 'vitest';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import { moveBoundary } from './cabinGeometry';

/** A wide body with 1000 in of cabin and pitches F 80, J 40, W 30, Y 28/31/34. */
const WIDE = {
  body: 'wide',
  seatingLengthIn: 1000,
  pitchIn: [80, 40, 30, 31],
  economyPitchIn: [28, 31, 34],
} as unknown as AircraftTypeInfo;

const NARROW = { ...WIDE, body: 'narrow' } as AircraftTypeInfo;

describe('moveBoundary', () => {
  it('sets the dragged cabin to whole rows and keeps the later ones', () => {
    expect(moveBoundary(WIDE, 'standard', [1, 2, 3], 1, 80 + 4 * 40 + 10)).toEqual([1, 4, 3]);
  });

  it('shrinks earlier cabins when dragged before the cabin starts', () => {
    expect(moveBoundary(WIDE, 'standard', [2, 2, 0], 1, 80)).toEqual([1, 0, 0]);
  });

  it('keeps the premium cabins inside the cabin length', () => {
    const rows = moveBoundary(WIDE, 'standard', [0, 0, 0], 1, 5000);
    expect(rows[1] * 40).toBeLessThanOrEqual(1000);
    expect(rows[1]).toBe(25);
  });

  it('never gives a narrow body first class', () => {
    expect(moveBoundary(NARROW, 'compact', [0, 1, 0], 1, 400)[0]).toBe(0);
  });
});
