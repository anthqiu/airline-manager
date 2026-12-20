import type { Rgb } from '../bindings/Rgb';

/** CSS custom properties derived from the accent colour, set on the root element. */
export type AccentVariables = {
  /** Fill of primary buttons, sliders and other accent controls. */
  '--accent': string;
  /** Text drawn on an `--accent` fill. */
  '--accent-text': string;
  /** Background of the current navigation item. */
  '--accent-soft': string;
  /** Background of a selected table row. */
  '--accent-softer': string;
  /** Link text on the dark interface. */
  '--accent-link': string;
};

/** Text colours tried on an accent fill; the one with more contrast wins. */
const LIGHT_TEXT = '#ffffff';
const DARK_TEXT = '#0b1622';
const LIGHT_TEXT_LUMINANCE = 1;
const DARK_TEXT_LUMINANCE = relativeLuminance({ r: 0x0b, g: 0x16, b: 0x22 });

/** Accent luminance under which links are lightened to stay readable on the dark background. */
const MIN_LINK_LUMINANCE = 0.3;
/** How far a dark accent is mixed toward white for link text, 0-1. */
const LINK_LIGHTEN = 0.45;

/**
 * Computes the WCAG relative luminance of an sRGB colour.
 *
 * @returns Luminance from 0 (black) to 1 (white).
 */
export function relativeLuminance({ r, g, b }: Rgb): number {
  const linear = (channel: number) => {
    const c = channel / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
}

/** WCAG contrast ratio between two luminances. */
function contrast(a: number, b: number): number {
  const [light, dark] = a > b ? [a, b] : [b, a];
  return (light + 0.05) / (dark + 0.05);
}

function toHex({ r, g, b }: Rgb): string {
  return `#${[r, g, b].map((c) => c.toString(16).padStart(2, '0')).join('')}`;
}

function mixWithWhite({ r, g, b }: Rgb, amount: number): Rgb {
  const mix = (c: number) => Math.round(c + (255 - c) * amount);
  return { r: mix(r), g: mix(g), b: mix(b) };
}

/**
 * Derives the interface's accent variables from the system accent colour.
 *
 * @param accent - The accent colour reported by the native shell.
 * @returns Values for the CSS custom properties in {@link AccentVariables}.
 */
export function accentVariables(accent: Rgb): AccentVariables {
  const luminance = relativeLuminance(accent);
  const text =
    contrast(luminance, LIGHT_TEXT_LUMINANCE) >= contrast(luminance, DARK_TEXT_LUMINANCE)
      ? LIGHT_TEXT
      : DARK_TEXT;
  const link = luminance < MIN_LINK_LUMINANCE ? mixWithWhite(accent, LINK_LIGHTEN) : accent;
  const { r, g, b } = accent;
  return {
    '--accent': toHex(accent),
    '--accent-text': text,
    '--accent-soft': `rgba(${r}, ${g}, ${b}, 0.25)`,
    '--accent-softer': `rgba(${r}, ${g}, ${b}, 0.18)`,
    '--accent-link': toHex(link),
  };
}
