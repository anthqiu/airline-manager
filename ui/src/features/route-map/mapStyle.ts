import type { StyleSpecification } from 'maplibre-gl';
import { BASEMAP_KEY } from './offlineBasemap';

/** Colours of the map, shared by the base style and the route layers. */
export const MAP_COLORS = {
  ocean: '#0b1622',
  land: '#1c2b3a',
  coastline: '#2f4458',
  boundary: '#3d5368',
  routeHover: '#ffffff',
  airport: '#e6edf3',
  airportTop: '#c9d6e3',
  airportMajor: '#8fa3b7',
  airportMinor: '#5d7186',
  picked: '#f2cc60',
  homeBase: '#3fb950',
  rivalRoute: '#a371f7',
} as const;

/** Width of country borders, solid and dashed. Unit: CSS pixels. */
const BOUNDARY_WIDTH_PX = 0.8;

/** Width and opacity of other airlines' route lines. */
export const RIVAL_ROUTE_STYLE = { widthPx: 1, opacity: 0.8 } as const;

/**
 * Opacity of route lines: normal, hovered, and dimmed (routes that do not
 * call at the one airport selected on the map).
 */
export const ROUTE_OPACITY = { normal: 0.8, hovered: 1, dimmed: 0.25 } as const;

/** Dot radius of airports by importance tier at zoom 1 and zoom 6. Unit: CSS pixels. */
export const AIRPORT_RADIUS_PX = {
  world_top: [3, 6],
  world_major: [2, 4.5],
  other: [1, 3],
} as const;

/** Extra radius of airports in the player's network. Unit: CSS pixels. */
export const NETWORK_AIRPORT_EXTRA_PX = 1.5;

/**
 * Builds the offline base style: ocean, land, lakes and country borders.
 *
 * @remarks
 * Settled borders are solid. Disputed borders, lines of control and the lines
 * claimed by each party are all dashed alike, so the map takes no side.
 *
 * The style has no glyphs or sprites, so it needs no network access. Labels
 * will be added with a bundled font in a later milestone.
 */
export function buildBaseStyle(): StyleSpecification {
  return {
    version: 8,
    sources: {
      basemap: {
        type: 'vector',
        url: `pmtiles://${BASEMAP_KEY}`,
        attribution: 'Natural Earth',
      },
    },
    layers: [
      { id: 'ocean', type: 'background', paint: { 'background-color': MAP_COLORS.ocean } },
      {
        id: 'land',
        type: 'fill',
        source: 'basemap',
        'source-layer': 'land',
        paint: { 'fill-color': MAP_COLORS.land },
      },
      {
        id: 'coastline',
        type: 'line',
        source: 'basemap',
        'source-layer': 'land',
        paint: { 'line-color': MAP_COLORS.coastline, 'line-width': 0.8 },
      },
      {
        id: 'lakes',
        type: 'fill',
        source: 'basemap',
        'source-layer': 'lakes',
        paint: { 'fill-color': MAP_COLORS.ocean, 'fill-outline-color': MAP_COLORS.coastline },
      },
      {
        id: 'boundaries',
        type: 'line',
        source: 'basemap',
        'source-layer': 'boundaries',
        filter: ['==', ['get', 'kind'], 'international'],
        paint: { 'line-color': MAP_COLORS.boundary, 'line-width': BOUNDARY_WIDTH_PX },
      },
      {
        id: 'disputed-boundaries',
        type: 'line',
        source: 'basemap',
        'source-layer': 'boundaries',
        filter: ['==', ['get', 'kind'], 'disputed'],
        paint: {
          'line-color': MAP_COLORS.boundary,
          'line-width': BOUNDARY_WIDTH_PX,
          'line-dasharray': [4, 3],
        },
      },
    ],
  };
}
