import { describe, expect, it } from 'vitest';
import { formatClassFares, formatFareLevels } from './formatFareLevels';

describe('formatFareLevels', () => {
  it('lists every class in order', () => {
    expect(formatFareLevels([10000, 9500, 10000, 11000], 'en')).toBe('100% / 95% / 100% / 110%');
  });

  it('dashes classes the route does not sell', () => {
    expect(formatFareLevels([10000, 9500, 10000, 11000], 'en', [false, true, false, true])).toBe(
      '– / 95% / – / 110%',
    );
  });

  it('formats class fares as money', () => {
    expect(formatClassFares([null, 80000, null, 22300], 'en')).toBe('– / $800 / – / $223');
  });
});
