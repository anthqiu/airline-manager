import { describe, expect, it } from 'vitest';
import { profitState, routeWidthPx } from './routeStyle';

describe('routeStyle', () => {
  it('interpolates and clamps the width by weekly frequency', () => {
    expect(routeWidthPx(0)).toBe(1);
    expect(routeWidthPx(7)).toBe(2);
    expect(routeWidthPx(21)).toBeCloseTo(3.75);
    expect(routeWidthPx(200)).toBe(6);
  });

  it('classifies profit, loss and routes not flown yet', () => {
    expect(profitState(null)).toBe('none');
    expect(profitState(-1)).toBe('loss');
    expect(profitState(0)).toBe('profit');
  });
});
