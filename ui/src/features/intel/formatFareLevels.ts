import { formatMoney, formatPercentBp } from '../../utils/format';

/**
 * Formats the fare level of every cabin class as "F / J / W / Y" percentages
 * of the suggested fare.
 *
 * @param levelsBp - Fare levels per class (first, business, premium economy, economy), in basis points.
 * @param locale - BCP 47 locale.
 * @param offered - Which classes the route sells; a class it does not sell shows "–". All by default.
 * @returns A string such as "100% / 95% / 100% / 110%".
 */
export function formatFareLevels(
  levelsBp: readonly number[],
  locale: string,
  offered?: readonly boolean[],
): string {
  return levelsBp
    .map((bp, c) => (offered && !offered[c] ? '–' : formatPercentBp(bp, locale, 0)))
    .join(' / ');
}

/**
 * Formats the fare of every cabin class as "F / J / W / Y" money amounts.
 *
 * @param faresCents - Fare per class in cents; `null` for a class the route does not sell.
 * @param locale - BCP 47 locale.
 * @returns A string such as "$1,200 / $800 / – / $223".
 */
export function formatClassFares(faresCents: readonly (number | null)[], locale: string): string {
  return faresCents.map((f) => (f === null ? '–' : formatMoney(f, locale))).join(' / ');
}
