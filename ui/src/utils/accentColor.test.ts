import { describe, expect, it } from 'vitest';
import { accentVariables, relativeLuminance } from './accentColor';

describe('accentVariables', () => {
  it('computes luminance at the ends of the range', () => {
    expect(relativeLuminance({ r: 0, g: 0, b: 0 })).toBe(0);
    expect(relativeLuminance({ r: 255, g: 255, b: 255 })).toBeCloseTo(1);
  });

  it('puts white text on a saturated blue and keeps it as the link colour', () => {
    const vars = accentVariables({ r: 0x00, g: 0x5f, b: 0xb8 });
    expect(vars['--accent']).toBe('#005fb8');
    expect(vars['--accent-text']).toBe('#ffffff');
    expect(vars['--accent-soft']).toBe('rgba(0, 95, 184, 0.25)');
    expect(vars['--accent-link']).not.toBe('#005fb8');
  });

  it('puts dark text on a light accent such as Windows "Light 2"', () => {
    const vars = accentVariables({ r: 0x99, g: 0xeb, b: 0xff });
    expect(vars['--accent-text']).toBe('#0b1622');
    expect(vars['--accent-link']).toBe('#99ebff');
  });
});
