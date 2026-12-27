/** Cents in $1 million, the unit prices are typed in. */
export const CENTS_PER_MILLION = 100_000_000;
/** Cents in $1 thousand, the unit rents are typed in. */
export const CENTS_PER_THOUSAND = 100_000;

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
