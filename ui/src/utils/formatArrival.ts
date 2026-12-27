import type { TFunction } from 'i18next';

/**
 * Says when an aircraft ordered now arrives, such as "next month".
 *
 * @param turns - Turns until the delivery; 0 for this month.
 * @param t - Translation function.
 */
export function formatArrival(turns: number, t: TFunction): string {
  if (turns === 0) return t('common:arrival.thisMonth');
  if (turns === 1) return t('common:arrival.nextMonth');
  return t('common:arrival.inMonths', { count: turns });
}
