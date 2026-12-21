import { describe, expect, it } from 'vitest';
import { formatFareLevels } from './formatFareLevels';

describe('formatFareLevels', () => {
  it('lists every class in order', () => {
    expect(formatFareLevels([10000, 9500, 10000, 11000], 'en')).toBe('100% / 95% / 100% / 110%');
  });
});
