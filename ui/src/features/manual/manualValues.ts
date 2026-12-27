import type { TFunction } from 'i18next';
import type { ManualFacts } from '../../bindings/ManualFacts';
import { formatClock, formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { formatArrival } from '../../utils/formatArrival';

/**
 * Formats the rule figures for the placeholders of the manual and the tour.
 *
 * @remarks
 * The unit a field name ends in selects the format; see the Rust type. This
 * keeps rule numbers out of the translation files.
 *
 * @param facts - The figures from the core.
 * @param t - Translation function, for the names of months.
 * @param locale - BCP 47 locale.
 * @returns One display string per field, keyed by the field's name.
 */
export function manualValues(
  facts: ManualFacts,
  t: TFunction,
  locale: string,
): Record<string, string> {
  const format = (name: string, value: number): string => {
    if (name.endsWith('Bp')) return formatPercentBp(value, locale, 0);
    if (name.endsWith('Cents')) return formatMoney(value, locale, true);
    if (name.endsWith('ClockMinute')) return formatClock(value);
    if (name.endsWith('DeliveryTurns')) return formatArrival(value, t);
    if (name.endsWith('Turns')) return t('manual:months', { count: value });
    if (name.endsWith('Thousands')) return formatCount(value * 1000, locale);
    return formatCount(value, locale);
  };
  return Object.fromEntries(
    Object.entries(facts).map(([name, value]) => [name, format(name, value)]),
  );
}
