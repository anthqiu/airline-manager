import { describe, expect, it } from 'vitest';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import { findNewTypes, NO_NEW_FILTER } from './newFilter';

const type = (id: number, values: Partial<AircraftTypeInfo>) =>
  ({
    id,
    manufacturer: 'Airbus',
    seatsMax: 180,
    rangeKm: 6000,
    listPriceCents: 100,
    dryLeaseCentsPerMonth: 10,
    inProduction: true,
    ...values,
  }) as AircraftTypeInfo;

const TYPES = [
  type(0, { seatsMax: 400, rangeKm: 15000, listPriceCents: 300, dryLeaseCentsPerMonth: 30 }),
  type(1, {}),
  type(2, { inProduction: false }),
  type(3, { manufacturer: 'Boeing', rangeKm: 7000, listPriceCents: 90, dryLeaseCentsPerMonth: 11 }),
];

const ids = (...args: Parameters<typeof findNewTypes>) => findNewTypes(...args).map((t) => t.id);

describe('findNewTypes', () => {
  it('lists every type in production in the order asked for', () => {
    expect(ids(TYPES, NO_NEW_FILTER, 'price')).toEqual([3, 1, 0]);
    expect(ids(TYPES, NO_NEW_FILTER, 'rent')).toEqual([1, 3, 0]);
    expect(ids(TYPES, NO_NEW_FILTER, 'seats')).toEqual([1, 3, 0]);
    expect(ids(TYPES, NO_NEW_FILTER, 'range')).toEqual([0, 3, 1]);
  });

  it('applies every filter', () => {
    const find = (filter: Partial<typeof NO_NEW_FILTER>) =>
      ids(TYPES, { ...NO_NEW_FILTER, ...filter }, 'price');
    expect(find({ manufacturer: 'Boeing' })).toEqual([3]);
    expect(find({ minSeats: 200 })).toEqual([0]);
    expect(find({ minRangeKm: 7000 })).toEqual([3, 0]);
    expect(find({ maxPriceCents: 90 })).toEqual([3]);
    expect(find({ maxRentCents: 10 })).toEqual([1]);
  });
});
