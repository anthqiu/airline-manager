import type { StyleSpecification } from 'maplibre-gl';
import { BASEMAP_KEY } from './offlineBasemap';

/** Colours of the map, shared by the base style and the route layers. */
export const MAP_COLORS = {
  ocean: '#0b1622',
  land: '#1c2b3a',
  coastline: '#2f4458',
  boundary: '#3d5368',
  routeShort: '#58a6ff',
  routeLong: '#f0883e',
  routeHover: '#ffffff',
  airport: '#e6edf3',
  airportMinor: '#6e8296',
  picked: '#f2cc60',
  homeBase: '#3fb950',
} as const;

/** Route distances (km) at the two ends of the short-to-long colour ramp. */
export const ROUTE_COLOR_RANGE_KM = [500, 12000] as const;

/** Width of route lines in CSS pixels: normal and hovered. */
export const ROUTE_WIDTH_PX = { normal: 1, hovered: 2.5 } as const;

/** Opacity of route lines: normal and hovered. */
export const ROUTE_OPACITY = { normal: 0.45, hovered: 1 } as const;

/**
 * Builds the offline base style: ocean, land, lakes and country borders.
 *
 * @remarks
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
        paint: {
          'line-color': MAP_COLORS.boundary,
          'line-width': 0.6,
          'line-dasharray': [2, 2],
        },
      },
    ],
  };
}
