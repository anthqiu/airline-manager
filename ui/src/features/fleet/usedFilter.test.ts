import { describe, expect, it } from 'vitest';
import { changeFilter, isFiltering, NO_FILTER } from './usedFilter';

const TYPES = [
  { id: 0, manufacturer: 'Airbus' },
  { id: 1, manufacturer: 'Boeing' },
];

describe('changeFilter', () => {
  it('drops a type of another manufacturer', () => {
    const filter = { ...NO_FILTER, aircraftType: 1, minSeats: 150 };
    expect(changeFilter(filter, { manufacturer: 'Airbus' }, TYPES)).toEqual({
      ...NO_FILTER,
      manufacturer: 'Airbus',
      minSeats: 150,
    });
  });

  it('keeps a type that still fits', () => {
    const filter = { ...NO_FILTER, aircraftType: 1 };
    expect(changeFilter(filter, { manufacturer: 'Boeing' }, TYPES).aircraftType).toBe(1);
    expect(changeFilter(filter, { manufacturer: null }, TYPES).aircraftType).toBe(1);
  });
});

describe('isFiltering', () => {
  it('tells an empty filter from one that restricts', () => {
    expect(isFiltering(NO_FILTER)).toBe(false);
    expect(isFiltering({ ...NO_FILTER, maxAgeYears: 10 })).toBe(true);
  });
});
