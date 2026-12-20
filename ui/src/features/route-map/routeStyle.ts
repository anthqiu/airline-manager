import type { ExpressionSpecification } from 'maplibre-gl';
import type { RouteRow } from '../../bindings/RouteRow';

/**
 * How routes are drawn: line width shows weekly frequency and colour shows
 * last month's result. Shared by the GeoJSON line layer and the WebGL polar
 * layer so both look the same.
 */

/** Last month's result of a route, as shown by its colour. */
export type ProfitState = 'profit' | 'loss' | 'none';

/** Route colour for each result; `none` is a route not flown yet. */
export const ROUTE_PROFIT_COLORS: Record<ProfitState, string> = {
  profit: '#3fb950',
  loss: '#f85149',
  none: '#8ba2b8',
};

/** Line width (CSS pixels) at given weekly round trips; linear in between, clamped at the ends. */
export const ROUTE_WIDTH_STOPS: ReadonlyArray<readonly [number, number]> = [
  [1, 1],
  [7, 2],
  [14, 3],
  [28, 4.5],
  [56, 6],
];

/** Extra width of a hovered route. Unit: CSS pixels. */
export const ROUTE_HOVER_EXTRA_PX = 1.5;

/** What the map needs to know about a route to style it. */
export type RouteStyleInput = {
  /** Round trips per week the airline wants to fly. */
  weeklyRoundTrips: number;
  /** Last month's route profit, or `null` if not flown yet. Unit: cents. */
  profitCents: number | null;
};

/** Classifies last month's profit for the route colour. */
export function profitState(profitCents: number | null): ProfitState {
  if (profitCents === null) {
    return 'none';
  }
  return profitCents < 0 ? 'loss' : 'profit';
}

/** Line width of a route in CSS pixels, from {@link ROUTE_WIDTH_STOPS}. */
export function routeWidthPx(weeklyRoundTrips: number): number {
  const stops = ROUTE_WIDTH_STOPS;
  if (weeklyRoundTrips <= stops[0][0]) {
    return stops[0][1];
  }
  for (let i = 1; i < stops.length; i += 1) {
    const [x1, y1] = stops[i];
    if (weeklyRoundTrips <= x1) {
      const [x0, y0] = stops[i - 1];
      return y0 + ((weeklyRoundTrips - x0) / (x1 - x0)) * (y1 - y0);
    }
  }
  return stops[stops.length - 1][1];
}

/** MapLibre expression for the line width, matching {@link routeWidthPx}. */
export function routeWidthExpression(): ExpressionSpecification {
  return [
    'interpolate',
    ['linear'],
    ['get', 'weeklyRoundTrips'],
    ...ROUTE_WIDTH_STOPS.flatMap(([trips, width]) => [trips, width]),
  ] as ExpressionSpecification;
}

/** MapLibre expression for the line colour, matching {@link ROUTE_PROFIT_COLORS}. */
export function routeColorExpression(): ExpressionSpecification {
  return [
    'match',
    ['get', 'profitState'],
    'profit',
    ROUTE_PROFIT_COLORS.profit,
    'loss',
    ROUTE_PROFIT_COLORS.loss,
    ROUTE_PROFIT_COLORS.none,
  ];
}

/**
 * Indexes the route list by route ID for styling.
 *
 * @param routes - The player's routes; missing routes style as new, daily.
 */
export function routeStyleIndex(routes: RouteRow[]): Map<number, RouteStyleInput> {
  return new Map(
    routes.map((r) => [
      r.id,
      {
        weeklyRoundTrips: r.weeklyRoundTrips,
        profitCents: r.lastMonth?.outlook.profitCents ?? null,
      },
    ]),
  );
}

/** Style of a route not in the index (e.g. while the list loads). */
export const DEFAULT_ROUTE_STYLE: RouteStyleInput = { weeklyRoundTrips: 7, profitCents: null };
