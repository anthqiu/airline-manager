import type { FeatureCollection, MultiLineString, Point } from 'geojson';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { AirportTier } from '../../bindings/AirportTier';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import {
  DEFAULT_ROUTE_STYLE,
  type ProfitState,
  type RouteStyleInput,
  profitState,
} from './routeStyle';

/** Properties of a route feature on the map. */
export type RouteFeatureProperties = {
  /** Route ID, also used as the feature ID for hover state. */
  id: number;
  /** IATA code of the origin airport. */
  origin: string;
  /** IATA code of the destination airport. */
  destination: string;
  /** Great-circle distance in kilometres. */
  distanceKm: number;
  /** Round trips per week; sets the line width. */
  weeklyRoundTrips: number;
  /** Last month's result; sets the line colour. */
  profitState: ProfitState;
};

/** Properties of an airport feature on the map. */
export type AirportFeatureProperties = {
  /** Airport ID. */
  id: number;
  /** IATA code. */
  iataCode: string;
  /** Display name. */
  name: string;
  /** City name, if the airport serves a city in the game. */
  cityName: string;
  /** Importance tier; sets the dot size and colour. */
  tier: AirportTier;
};

/**
 * Converts the core's route network into GeoJSON lines for MapLibre.
 *
 * @remarks
 * This is a pure format conversion. The arc geometry is computed by the core;
 * frequency and profit come from the route list.
 *
 * @param network - Route network returned by the core.
 * @param styles - Frequency and last month's profit by route ID.
 * @returns One line feature per route.
 */
export function routeNetworkToGeoJson(
  network: RouteNetwork,
  styles: Map<number, RouteStyleInput>,
): FeatureCollection<MultiLineString, RouteFeatureProperties> {
  const codeById = new Map(network.airports.map((a) => [a.id, a.iataCode]));
  return {
    type: 'FeatureCollection',
    features: network.routes.map((route) => {
      const style = styles.get(route.id) ?? DEFAULT_ROUTE_STYLE;
      return {
        type: 'Feature',
        id: route.id,
        geometry: { type: 'MultiLineString', coordinates: route.pathParts },
        properties: {
          id: route.id,
          origin: codeById.get(route.origin) ?? '?',
          destination: codeById.get(route.destination) ?? '?',
          distanceKm: route.distanceKm,
          weeklyRoundTrips: style.weeklyRoundTrips,
          profitState: profitState(style.profitCents),
        },
      };
    }),
  };
}

/** Properties of another airline's route on the map. */
export type RivalRouteProperties = {
  /** Operating airline's name. */
  airline: string;
};

/**
 * Converts other airlines' routes into GeoJSON lines for the competitor layer.
 *
 * @remarks
 * Arcs over the poles (`polarParts`) are left out: the competitor layer is
 * context, and only the player's routes get the custom polar layer.
 *
 * @param network - The other airlines' network from the core.
 * @param airlineName - Name lookup by airline ID.
 * @returns One line feature per route.
 */
export function rivalNetworkToGeoJson(
  network: RouteNetwork,
  airlineName: (id: number) => string,
): FeatureCollection<MultiLineString, RivalRouteProperties> {
  return {
    type: 'FeatureCollection',
    features: network.routes.map((route) => ({
      type: 'Feature',
      id: route.id,
      geometry: { type: 'MultiLineString', coordinates: route.pathParts },
      properties: { airline: airlineName(route.airline) },
    })),
  };
}

/**
 * Converts the full airport list into GeoJSON for the airport layers.
 *
 * @remarks
 * Airports without a city cannot host routes; they are left out so the
 * player cannot pick them.
 *
 * @param airports - Every airport, as listed by the core.
 * @returns One point feature per airport that serves a city.
 */
export function airportsToGeoJson(
  airports: AirportInfo[],
): FeatureCollection<Point, AirportFeatureProperties> {
  return {
    type: 'FeatureCollection',
    features: airports
      .filter((airport) => airport.city !== null)
      .map((airport) => ({
        type: 'Feature',
        id: airport.id,
        geometry: { type: 'Point', coordinates: [airport.lonDeg, airport.latDeg] },
        properties: {
          id: airport.id,
          iataCode: airport.iataCode,
          name: airport.name,
          cityName: airport.cityName ?? '',
          tier: airport.tier,
        },
      })),
  };
}
