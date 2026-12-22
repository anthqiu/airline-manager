import { describe, expect, it } from 'vitest';
import { formatClock, formatDecimal, formatDuration, formatMoney, formatPercentBp } from './format';

describe('format helpers', () => {
  it('formats cents as dollars', () => {
    expect(formatMoney(123456, 'en')).toBe('$1,235');
    expect(formatMoney(1_234_000_000, 'en', true)).toBe('$12.3M');
    expect(formatMoney(-50000, 'en')).toBe('-$500');
  });

  it('formats basis points as percent', () => {
    expect(formatPercentBp(8350, 'en')).toBe('83.5%');
    expect(formatPercentBp(0, 'en', 0)).toBe('0%');
  });

  it('formats decimals with the separator of the language', () => {
    expect(formatDecimal(1, 'en')).toBe('1.00');
    expect(formatDecimal(0.987, 'de')).toBe('0,99');
    expect(formatDecimal(5.08, 'fr', 1)).toBe('5,1');
  });

  it('formats durations and clock times', () => {
    expect(formatDuration(125)).toBe('2:05');
    expect(formatClock(1440 * 3 + 7 * 60 + 30)).toBe('07:30');
    expect(formatClock(10080 + 15)).toBe('00:15');
  });
});
