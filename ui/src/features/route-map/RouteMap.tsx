import {
  type ErrorEvent,
  Map as MapLibreMap,
  type MapMouseEvent,
  NavigationControl,
  Popup,
} from 'maplibre-gl';
import { useEffect, useRef } from 'react';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import {
  MAP_COLORS,
  ROUTE_COLOR_RANGE_KM,
  ROUTE_OPACITY,
  ROUTE_WIDTH_PX,
  buildBaseStyle,
} from './mapStyle';
import { PolarRouteLayer } from './polarRouteLayer';
import { registerOfflineBasemap } from './offlineBasemap';
import { routeNetworkToGeoJson } from './routeNetworkToGeoJson';

/** Map projection offered by the map screen. */
export type MapProjection = 'mercator' | 'globe';

/** Props of {@link RouteMap}. */
export type RouteMapProps = {
  /** Network to draw. */
  network: RouteNetwork;
  /** Projection to use; can change while the map is shown. */
  projection: MapProjection;
  /** Called with a message if the map fails to load. */
  onError?: (message: string) => void;
};

/**
 * Shows the offline world basemap with the route network on top.
 *
 * Routes are coloured from short (blue) to long (orange) and highlighted on
 * hover with a popup naming the city pair. Airports are drawn as dots.
 */
export function RouteMap({ network, projection, onError }: RouteMapProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<MapLibreMap | null>(null);
  const projectionRef = useRef(projection);
  const onErrorRef = useRef(onError);

  useEffect(() => {
    onErrorRef.current = onError;
  }, [onError]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) {
      return;
    }
    let map: MapLibreMap | null = null;
    let isDisposed = false;

    registerOfflineBasemap()
      .then(() => {
        if (isDisposed) {
          return;
        }
        map = new MapLibreMap({
          container,
          style: buildBaseStyle(),
          center: [20, 25],
          zoom: 1.4,
          minZoom: 0.5,
          maxZoom: 8,
          attributionControl: false,
          renderWorldCopies: true,
        });
        mapRef.current = map;
        map.addControl(new NavigationControl({ showCompass: true }), 'top-right');
        map.on('error', (event: ErrorEvent) => onErrorRef.current?.(event.error.message));
        map.on('style.load', () => {
          if (map) {
            map.setProjection({ type: projectionRef.current });
            addNetworkLayers(map, network);
          }
        });
      })
      .catch((error: unknown) => onErrorRef.current?.(String(error)));

    return () => {
      isDisposed = true;
      map?.remove();
      mapRef.current = null;
    };
  }, [network]);

  useEffect(() => {
    projectionRef.current = projection;
    const map = mapRef.current;
    if (map?.isStyleLoaded()) {
      map.setProjection({ type: projection });
    }
  }, [projection]);

  return <div ref={containerRef} className="route-map" />;
}

/** Adds the route and airport layers plus hover interaction to a loaded map. */
function addNetworkLayers(map: MapLibreMap, network: RouteNetwork): void {
  const { routes, airports } = routeNetworkToGeoJson(network);
  map.addSource('routes', { type: 'geojson', data: routes });
  map.addSource('airports', { type: 'geojson', data: airports });

  map.addLayer({
    id: 'routes',
    type: 'line',
    source: 'routes',
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': [
        'case',
        ['boolean', ['feature-state', 'hover'], false],
        MAP_COLORS.routeHover,
        [
          'interpolate',
          ['linear'],
          ['get', 'distanceKm'],
          ROUTE_COLOR_RANGE_KM[0],
          MAP_COLORS.routeShort,
          ROUTE_COLOR_RANGE_KM[1],
          MAP_COLORS.routeLong,
        ],
      ],
      'line-width': [
        'case',
        ['boolean', ['feature-state', 'hover'], false],
        ROUTE_WIDTH_PX.hovered,
        ROUTE_WIDTH_PX.normal,
      ],
      'line-opacity': [
        'case',
        ['boolean', ['feature-state', 'hover'], false],
        ROUTE_OPACITY.hovered,
        ROUTE_OPACITY.normal,
      ],
    },
  });
  const polarRoutes = new PolarRouteLayer(network);
  map.addLayer(polarRoutes);
  map.addLayer({
    id: 'airports',
    type: 'circle',
    source: 'airports',
    paint: {
      'circle-radius': ['interpolate', ['linear'], ['zoom'], 1, 1.5, 6, 4],
      'circle-color': MAP_COLORS.airport,
      'circle-opacity': 0.85,
    },
  });

  const popup = new Popup({ closeButton: false, closeOnClick: false, offset: 8 });
  const routeLabels = new Map(
    routes.features.map((f) => [
      f.properties.id,
      `${f.properties.origin} – ${f.properties.destination} · ${f.properties.distanceKm.toLocaleString()} km`,
    ]),
  );
  let hoveredId: number | undefined;
  const setHoveredRoute = (id: number | undefined) => {
    if (id === hoveredId) {
      return;
    }
    if (hoveredId !== undefined) {
      map.setFeatureState({ source: 'routes', id: hoveredId }, { hover: false });
    }
    if (id !== undefined) {
      map.setFeatureState({ source: 'routes', id }, { hover: true });
    }
    hoveredId = id;
    polarRoutes.setHoveredRoute(id);
    map.triggerRepaint();
  };

  // One handler for all hover targets: MapLibre's per-layer events cannot see
  // the custom polar layer, which does its own hit test.
  map.on('mousemove', (event: MapMouseEvent) => {
    const airport = map.queryRenderedFeatures(event.point, { layers: ['airports'] })[0];
    const routeFeature = map.queryRenderedFeatures(event.point, { layers: ['routes'] })[0];
    const routeId =
      routeFeature?.id !== undefined ? Number(routeFeature.id) : polarRoutes.pick(map, event.point);
    setHoveredRoute(airport ? undefined : routeId);

    let label: string | undefined;
    if (airport) {
      const { iataCode, name } = airport.properties as { iataCode: string; name: string };
      label = `${iataCode} · ${name}`;
    } else if (routeId !== undefined) {
      label = routeLabels.get(routeId);
    }
    if (label) {
      map.getCanvas().style.cursor = 'pointer';
      popup.setLngLat(event.lngLat).setText(label).addTo(map);
    } else {
      map.getCanvas().style.cursor = '';
      popup.remove();
    }
  });
  map.on('mouseout', () => {
    setHoveredRoute(undefined);
    popup.remove();
  });
}
