import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CommonFilter } from './MarketFilters';

/** Orders of the new aircraft types. */
export type NewSort = 'price' | 'rent' | 'seats' | 'range';

/** Orders of the new aircraft types, in the order the menu lists them. */
export const NEW_SORTS: NewSort[] = ['price', 'rent', 'seats', 'range'];

/** A filter that matches every type. */
export const NO_NEW_FILTER: CommonFilter = {
  manufacturer: null,
  minSeats: null,
  minRangeKm: null,
  maxPriceCents: null,
  maxRentCents: null,
};

/** Sort keys, lowest first. */
const SORT_KEYS: Record<NewSort, (type: AircraftTypeInfo) => number> = {
  price: (type) => type.listPriceCents,
  rent: (type) => type.dryLeaseCentsPerMonth,
  seats: (type) => type.seatsMax,
  range: (type) => -type.rangeKm,
};

/**
 * The types in production that match a filter.
 *
 * @param types - The catalogue's types.
 * @param filter - What to look for.
 * @param sort - Order of the result; ties go by ID.
 */
export function findNewTypes(
  types: AircraftTypeInfo[],
  filter: CommonFilter,
  sort: NewSort,
): AircraftTypeInfo[] {
  const key = SORT_KEYS[sort];
  return types
    .filter(
      (type) =>
        type.inProduction &&
        (filter.manufacturer === null || type.manufacturer === filter.manufacturer) &&
        type.seatsMax >= (filter.minSeats ?? 0) &&
        type.rangeKm >= (filter.minRangeKm ?? 0) &&
        type.listPriceCents <= (filter.maxPriceCents ?? Infinity) &&
        type.dryLeaseCentsPerMonth <= (filter.maxRentCents ?? Infinity),
    )
    .sort((a, b) => key(a) - key(b) || a.id - b.id);
}
