import type { FeatureCollection, MultiLineString, Point } from 'geojson';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { RouteNetwork } from '../../bindings/RouteNetwork';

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
};

/** Properties of an airport feature on the map. */
export type AirportFeatureProperties = {
  /** Airport ID. */
  id: number;
  /** IATA code. */
  iataCode: string;
  /** Display name. */
  name: string;
};

/**
 * Converts the core's route network into GeoJSON for MapLibre.
 *
 * @remarks
 * This is a pure format conversion. The arc geometry is computed by the core.
 *
 * @param network - Route network returned by the core.
 * @returns One line feature per route and one point feature per airport.
 */
export function routeNetworkToGeoJson(network: RouteNetwork): {
  routes: FeatureCollection<MultiLineString, RouteFeatureProperties>;
  airports: FeatureCollection<Point, AirportFeatureProperties>;
} {
  const codeById = new Map(network.airports.map((a) => [a.id, a.iataCode]));
  return {
    routes: {
      type: 'FeatureCollection',
      features: network.routes.map((route) => ({
        type: 'Feature',
        id: route.id,
        geometry: { type: 'MultiLineString', coordinates: route.pathParts },
        properties: {
          id: route.id,
          origin: codeById.get(route.origin) ?? '?',
          destination: codeById.get(route.destination) ?? '?',
          distanceKm: route.distanceKm,
        },
      })),
    },
    airports: {
      type: 'FeatureCollection',
      features: network.airports.map((airport) => ({
        type: 'Feature',
        id: airport.id,
        geometry: { type: 'Point', coordinates: [airport.lonDeg, airport.latDeg] },
        properties: { id: airport.id, iataCode: airport.iataCode, name: airport.name },
      })),
    },
  };
}

/** Properties of a feature in the all-airports layer. */
export type AirportPickProperties = AirportFeatureProperties & {
  /** City name, if the airport serves a city in the game. */
  cityName: string;
};

/**
 * Converts the full airport list into GeoJSON for the clickable airport layer.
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
): FeatureCollection<Point, AirportPickProperties> {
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
        },
      })),
  };
}
