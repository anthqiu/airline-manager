import { describe, expect, it } from 'vitest';
import { isFiltering, NO_FILTER, parseLimit, withManufacturer } from './usedFilter';

const TYPES = [
  { id: 0, manufacturer: 'Airbus' },
  { id: 1, manufacturer: 'Boeing' },
];

describe('withManufacturer', () => {
  it('drops a type of another manufacturer', () => {
    const filter = { ...NO_FILTER, aircraftType: 1, minSeats: 150 };
    expect(withManufacturer(filter, 'Airbus', TYPES)).toEqual({
      ...NO_FILTER,
      manufacturer: 'Airbus',
      minSeats: 150,
    });
  });

  it('keeps a type that still fits', () => {
    const filter = { ...NO_FILTER, aircraftType: 1 };
    expect(withManufacturer(filter, 'Boeing', TYPES).aircraftType).toBe(1);
    expect(withManufacturer(filter, null, TYPES).aircraftType).toBe(1);
  });
});

describe('parseLimit', () => {
  it('converts to cents', () => {
    expect(parseLimit('12.5', 100_000_000)).toBe(1_250_000_000);
  });

  it('treats empty, zero and negative input as no limit', () => {
    expect(['', '0', '-3', 'x'].map((text) => parseLimit(text, 100))).toEqual([
      null,
      null,
      null,
      null,
    ]);
  });
});

describe('isFiltering', () => {
  it('tells an empty filter from one that restricts', () => {
    expect(isFiltering(NO_FILTER)).toBe(false);
    expect(isFiltering({ ...NO_FILTER, maxAgeYears: 10 })).toBe(true);
  });
});
