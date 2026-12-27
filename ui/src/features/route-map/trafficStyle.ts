import type { ExpressionSpecification } from 'maplibre-gl';
import type { LinkSupply } from '../../bindings/LinkSupply';

/**
 * How the airport view draws traffic: dot colour is how busy an airport is,
 * dot size how strong its demand. Links are coloured by supply and as wide
 * as the demand. The levels come from the core.
 */

/** Dot colour by busy level, 0 (no flights) first. */
export const BUSY_COLORS = [
  '#5d7186',
  '#3d8bbf',
  '#3fb8a8',
  '#f2cc60',
  '#f0883e',
  '#f85149',
] as const;

/** Dot radius by demand level at zoom 1 and zoom 6, level 0 first. Unit: CSS pixels. */
export const DEMAND_RADIUS_PX: ReadonlyArray<readonly [number, number]> = [
  [0.8, 2.5],
  [1.2, 4],
  [1.8, 6],
  [2.8, 9],
  [4.5, 13],
  [7, 18],
];

/** Link colour by supply. */
export const SUPPLY_COLORS: Record<LinkSupply, string> = {
  unserved: '#8ba2b8',
  short: '#f85149',
  balanced: '#3fb950',
  ample: '#58a6ff',
};

/** Supply classes in legend order. */
export const SUPPLY_ORDER: LinkSupply[] = ['unserved', 'short', 'balanced', 'ample'];

/** Link width by demand level, level 0 first. Unit: CSS pixels. */
export const LINK_WIDTH_PX = [0.75, 1, 2, 3, 4.5, 6] as const;

/** Colours of the live flights. */
export const FLIGHT_COLORS = {
  own: '#f2cc60',
  rival: '#a371f7',
  selected: '#ff6b5e',
} as const;

/** Clamps a level from the core to the styles there are. */
function styleAt<T>(styles: readonly T[], level: number): T {
  return styles[Math.min(level, styles.length - 1)];
}

/** Colour of a busy level. */
export function busyColor(level: number): string {
  return styleAt(BUSY_COLORS, level);
}

/** Width of a link of a demand level. Unit: CSS pixels. */
export function linkWidthPx(level: number): number {
  return styleAt(LINK_WIDTH_PX, level);
}

/** Dot radius by the `demandLevel` property, interpolated over zoom, plus `extra` pixels. */
export function demandRadiusExpression(extra: number): ExpressionSpecification {
  const byLevel = (zoomIndex: 0 | 1) => [
    'match',
    ['get', 'demandLevel'],
    ...DEMAND_RADIUS_PX.slice(1).flatMap((radius, i) => [i + 1, radius[zoomIndex] + extra]),
    DEMAND_RADIUS_PX[0][zoomIndex] + extra,
  ];
  return [
    'interpolate',
    ['linear'],
    ['zoom'],
    1,
    byLevel(0),
    6,
    byLevel(1),
  ] as unknown as ExpressionSpecification;
}

/** Dot colour by the `busyLevel` property. */
export function busyColorExpression(): ExpressionSpecification {
  return [
    'match',
    ['get', 'busyLevel'],
    ...BUSY_COLORS.slice(1).flatMap((color, i) => [i + 1, color]),
    BUSY_COLORS[0],
  ] as unknown as ExpressionSpecification;
}
