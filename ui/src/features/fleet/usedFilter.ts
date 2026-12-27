import type { AircraftTypeId } from '../../bindings/AircraftTypeId';
import type { UsedMarketFilter } from '../../bindings/UsedMarketFilter';
import type { UsedMarketSort } from '../../bindings/UsedMarketSort';

/** Orders of the search results, in the order the menu lists them. */
export const USED_SORTS: UsedMarketSort[] = ['price', 'rent', 'age', 'next_check'];

/** A filter that matches every aircraft on offer. */
export const NO_FILTER: UsedMarketFilter = {
  manufacturer: null,
  aircraftType: null,
  minSeats: null,
  minRangeKm: null,
  maxAgeYears: null,
  maxPriceCents: null,
  maxRentCents: null,
  minCheckInTurns: null,
};

/** Whether a filter leaves anything out. */
export function isFiltering(filter: Record<string, unknown>): boolean {
  return Object.values(filter).some((value) => value !== null);
}

/**
 * Changes a filter, dropping a chosen type that the new manufacturer does not build.
 *
 * @param filter - The filter to change.
 * @param changed - The new values.
 * @param types - The catalogue's types.
 */
export function changeFilter(
  filter: UsedMarketFilter,
  changed: Partial<UsedMarketFilter>,
  types: { id: AircraftTypeId; manufacturer: string }[],
): UsedMarketFilter {
  const next = { ...filter, ...changed };
  const chosen = types.find((type) => type.id === next.aircraftType);
  const fits = !chosen || next.manufacturer === null || chosen.manufacturer === next.manufacturer;
  return fits ? next : { ...next, aircraftType: null };
}
