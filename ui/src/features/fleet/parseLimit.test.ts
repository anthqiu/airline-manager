import { describe, expect, it } from 'vitest';
import { parseLimit } from './parseLimit';

describe('parseLimit', () => {
  it('converts to cents', () => {
    expect(parseLimit('12.5', 100_000_000)).toBe(1_250_000_000);
  });

  it('treats empty, zero and negative input as no limit', () => {
    expect(['', '0', '-3', 'x'].map((text) => parseLimit(text, 100))).toEqual([
      null,
      null,
      null,
      null,
    ]);
  });
});
