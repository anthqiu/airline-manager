import type { GameDate } from '../bindings/GameDate';

/**
 * Formats an amount of money stored in minor units for display.
 *
 * @param cents - Amount in minor units (cents), as sent by the core.
 * @param locale - BCP 47 locale used for grouping.
 * @param compact - Shorten large amounts, e.g. "$12.3M".
 * @returns A localised string such as "$1,234".
 */
export function formatMoney(cents: number, locale: string, compact = false): string {
  return new Intl.NumberFormat(locale, {
    style: 'currency',
    currency: 'USD',
    notation: compact ? 'compact' : 'standard',
    maximumFractionDigits: compact ? 1 : 0,
  }).format(cents / 100);
}

/**
 * Formats a value in basis points as a percentage.
 *
 * @param bp - Value in basis points (10000 = 100%).
 * @param digits - Fraction digits to show.
 */
export function formatPercentBp(bp: number, locale: string, digits = 1): string {
  return new Intl.NumberFormat(locale, {
    style: 'percent',
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(bp / 10000);
}

/** Formats a whole number with grouping. */
export function formatCount(value: number, locale: string): string {
  return new Intl.NumberFormat(locale).format(value);
}

/**
 * Formats a number with a fixed number of decimals, e.g. an index around 1.00.
 *
 * @param digits - Fraction digits to show.
 */
export function formatDecimal(value: number, locale: string, digits = 2): string {
  return new Intl.NumberFormat(locale, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(value);
}

/**
 * Formats a duration in minutes as hours and minutes, e.g. "2:05".
 *
 * @param minutes - Non-negative duration.
 */
export function formatDuration(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  return `${hours}:${String(Math.round(minutes % 60)).padStart(2, '0')}`;
}

/**
 * Formats a minute of the week (from Monday 00:00 UTC) as a clock time.
 *
 * @param minuteOfWeek - Minutes since Monday 00:00; values past the week wrap.
 * @returns The time of day, e.g. "07:30".
 */
export function formatClock(minuteOfWeek: number): string {
  const minuteOfDay = ((minuteOfWeek % 1440) + 1440) % 1440;
  const h = Math.floor(minuteOfDay / 60);
  const m = minuteOfDay % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
}

/** Key and parameters of the translated "Year Y, Month M" label of a game date. */
export function gameDateParams(date: GameDate): { year: number; month: number } {
  return { year: date.year, month: date.month };
}
