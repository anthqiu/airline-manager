import type { FeatureCollection, MultiLineString, Point } from 'geojson';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { AirportLinks } from '../../bindings/AirportLinks';
import type { AirportTrafficMap } from '../../bindings/AirportTrafficMap';
import type { AirportTier } from '../../bindings/AirportTier';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import {
  DEFAULT_ROUTE_STYLE,
  type ProfitState,
  type RouteStyleInput,
  profitState,
} from './routeStyle';
import { SUPPLY_COLORS, linkWidthPx } from './trafficStyle';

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
  /** Busy level from the core, 0 without traffic data; sets the colour in the airport view. */
  busyLevel: number;
  /** Demand level from the core, 0 without traffic data; sets the size in the airport view. */
  demandLevel: number;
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
 * @param traffic - Traffic of the airports, for the airport view.
 * @returns One point feature per airport that serves a city.
 */
export function airportsToGeoJson(
  airports: AirportInfo[],
  traffic: AirportTrafficMap | null = null,
): FeatureCollection<Point, AirportFeatureProperties> {
  const trafficById = new Map((traffic?.airports ?? []).map((a) => [a.airport, a]));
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
          busyLevel: trafficById.get(airport.id)?.busyLevel ?? 0,
          demandLevel: trafficById.get(airport.id)?.demandLevel ?? 0,
        },
      })),
  };
}

/** Properties of a link between the selected airport and another one. */
export type LinkFeatureProperties = {
  /** Line colour, by supply. */
  color: string;
  /** Line width, by demand. Unit: CSS pixels. */
  widthPx: number;
};

/**
 * Converts the links of the selected airport into GeoJSON lines.
 *
 * @param links - Links from the core, or `null` for none.
 * @returns One line feature per link, whose ID is the other airport's,
 *   weakest demand first so that strong links are drawn on top.
 */
export function airportLinksToGeoJson(
  links: AirportLinks | null,
): FeatureCollection<MultiLineString, LinkFeatureProperties> {
  return {
    type: 'FeatureCollection',
    features: [...(links?.links ?? [])].reverse().map((link) => ({
      type: 'Feature',
      id: link.airport,
      geometry: { type: 'MultiLineString', coordinates: link.pathParts },
      properties: {
        color: SUPPLY_COLORS[link.supply],
        widthPx: linkWidthPx(link.demandLevel),
      },
    })),
  };
}
