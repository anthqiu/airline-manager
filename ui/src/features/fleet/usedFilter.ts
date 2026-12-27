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
export function isFiltering(filter: UsedMarketFilter): boolean {
  return Object.values(filter).some((value) => value !== null);
}

/**
 * Changes the manufacturer, dropping a chosen type another one builds.
 *
 * @param filter - The filter to change.
 * @param manufacturer - The new manufacturer; `null` for any.
 * @param types - The catalogue's types.
 */
export function withManufacturer(
  filter: UsedMarketFilter,
  manufacturer: string | null,
  types: { id: AircraftTypeId; manufacturer: string }[],
): UsedMarketFilter {
  const chosen = types.find((type) => type.id === filter.aircraftType);
  const fits = !chosen || manufacturer === null || chosen.manufacturer === manufacturer;
  return { ...filter, manufacturer, aircraftType: fits ? filter.aircraftType : null };
}

/**
 * Reads a money limit typed in larger units.
 *
 * @param text - What the player typed, e.g. "12.5".
 * @param centsPerUnit - Cents in one of the units, e.g. 100 million for $ million.
 * @returns The limit in cents, or `null` for no limit (empty or not above zero).
 */
export function parseLimit(text: string, centsPerUnit: number): number | null {
  const value = Number(text);
  return Number.isFinite(value) && value > 0 ? Math.round(value * centsPerUnit) : null;
}
