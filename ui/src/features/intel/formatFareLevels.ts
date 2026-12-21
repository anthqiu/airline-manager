import { formatPercentBp } from '../../utils/format';

/**
 * Formats the fare level of every cabin class as "F / J / W / Y" percentages
 * of the suggested fare.
 *
 * @param levelsBp - Fare levels per class (first, business, premium economy, economy), in basis points.
 * @param locale - BCP 47 locale.
 * @returns A string such as "100% / 95% / 100% / 110%".
 */
export function formatFareLevels(levelsBp: readonly number[], locale: string): string {
  return levelsBp.map((bp) => formatPercentBp(bp, locale, 0)).join(' / ');
}
