import type { Map as MapLibreMap } from 'maplibre-gl';

/** A position on the map container. Unit: CSS pixels. */
export type ScreenPoint = { x: number; y: number };

/** Screen position of a `[lon, lat]` point, or `null` on the far side of the globe. */
export type Projector = (point: [number, number]) => ScreenPoint | null;

/**
 * Builds the screen projection of the map as it is now.
 *
 * @param map - The map; call again after its camera moved.
 */
export function projectorOf(map: MapLibreMap): Projector {
  if (map.getProjection()?.type !== 'globe') {
    return (point) => map.project(point);
  }
  const center = map.getCenter();
  const view = unitVector(center.lng, center.lat);
  const limit = horizonCosine(map);
  return (point) => {
    const v = unitVector(point[0], point[1]);
    return v[0] * view[0] + v[1] * view[1] + v[2] * view[2] < limit ? null : map.project(point);
  };
}

/**
 * Cosine of the angle from the view centre to the globe's horizon. The
 * camera sees less of the globe the closer it is.
 */
function horizonCosine(map: MapLibreMap): number {
  const latitude = (map.getCenter().lat * Math.PI) / 180;
  // MapLibre's world is 512 px wide at zoom 0, and the globe matches its scale at the centre.
  const radius = (512 * 2 ** map.getZoom()) / (2 * Math.PI * Math.cos(latitude));
  const halfView = (map.getVerticalFieldOfView() * Math.PI) / 360;
  const distance = map.getContainer().clientHeight / (2 * Math.tan(halfView));
  return radius / (radius + distance);
}

function unitVector(lonDeg: number, latDeg: number): [number, number, number] {
  const lon = (lonDeg * Math.PI) / 180;
  const lat = (latDeg * Math.PI) / 180;
  return [Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat)];
}
