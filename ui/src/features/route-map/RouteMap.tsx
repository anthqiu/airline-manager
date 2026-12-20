import {
  type ErrorEvent,
  type ExpressionSpecification,
  type GeoJSONSource,
  type MapGeoJSONFeature,
  Map as MapLibreMap,
  type MapMouseEvent,
  NavigationControl,
  Popup,
} from 'maplibre-gl';
import { useEffect, useRef, useState } from 'react';
import type { AirportId } from '../../bindings/AirportId';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { RouteId } from '../../bindings/RouteId';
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
import { airportsToGeoJson, routeNetworkToGeoJson } from './routeNetworkToGeoJson';

/** Map projection offered by the map screen. */
export type MapProjection = 'mercator' | 'globe';

/** Props of {@link RouteMap}. */
export type RouteMapProps = {
  /** The player's network to draw. */
  network: RouteNetwork;
  /** Every airport; those serving a city can be clicked. */
  airports: AirportInfo[];
  /** Airports the player has picked, highlighted. */
  pickedAirports: AirportId[];
  /** The player's home base, drawn with a ring; `null` before a game starts. */
  homeBase: AirportId | null;
  /** Projection to use; can change while the map is shown. */
  projection: MapProjection;
  /** Called when the player clicks an airport. */
  onAirportClick?: (airport: AirportId) => void;
  /** Called when the player clicks a route. */
  onRouteClick?: (route: RouteId) => void;
  /** Called with a message if the map fails to load. */
  onError?: (message: string) => void;
};

/** How far from an airport dot a click or hover still hits it. Unit: CSS pixels. */
const AIRPORT_HIT_RADIUS_PX = 6;

/** Sources whose data follows the props. */
const SOURCES = ['routes', 'network-airports', 'all-airports'] as const;

/**
 * Shows the offline world basemap with the player's network on top.
 *
 * Routes are coloured from short (blue) to long (orange) and highlighted on
 * hover with a popup naming the city pair. Every airport that serves a city
 * is drawn as a small dot the player can click; airports in the network are
 * brighter, picked airports are yellow and the home base has a green ring.
 *
 * @remarks
 * The map is created once; later changes to the props update the GeoJSON
 * sources and layer filters in place, so the camera does not reset.
 */
export function RouteMap({
  network,
  airports,
  pickedAirports,
  homeBase,
  projection,
  onAirportClick,
  onRouteClick,
  onError,
}: RouteMapProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<MapLibreMap | null>(null);
  const polarRef = useRef<PolarRouteLayer | null>(null);
  const routeLabelsRef = useRef(new Map<number, string>());
  const projectionRef = useRef(projection);
  const handlersRef = useRef({ onAirportClick, onRouteClick, onError });
  const [isReady, setIsReady] = useState(false);

  useEffect(() => {
    handlersRef.current = { onAirportClick, onRouteClick, onError };
  }, [onAirportClick, onRouteClick, onError]);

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
        map.on('error', (event: ErrorEvent) => handlersRef.current.onError?.(event.error.message));
        map.on('style.load', () => {
          if (map) {
            map.setProjection({ type: projectionRef.current });
            addLayers(map, polarRef, routeLabelsRef.current, handlersRef);
            setIsReady(true);
          }
        });
      })
      .catch((error: unknown) => handlersRef.current.onError?.(String(error)));

    return () => {
      isDisposed = true;
      map?.remove();
      mapRef.current = null;
      setIsReady(false);
    };
  }, []);

  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    const { routes, airports: served } = routeNetworkToGeoJson(network);
    (map.getSource('routes') as GeoJSONSource).setData(routes);
    (map.getSource('network-airports') as GeoJSONSource).setData(served);
    routeLabelsRef.current.clear();
    for (const feature of routes.features) {
      const { id, origin, destination, distanceKm } = feature.properties;
      routeLabelsRef.current.set(
        id,
        `${origin} – ${destination} · ${distanceKm.toLocaleString()} km`,
      );
    }
    if (map.getLayer('polar-routes')) {
      map.removeLayer('polar-routes');
    }
    const polar = new PolarRouteLayer(network);
    polarRef.current = polar;
    map.addLayer(polar, 'all-airports');
  }, [isReady, network]);

  useEffect(() => {
    const map = mapRef.current;
    if (isReady && map) {
      (map.getSource('all-airports') as GeoJSONSource).setData(airportsToGeoJson(airports));
    }
  }, [isReady, airports]);

  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    map.setFilter('picked-airports', ['in', ['get', 'id'], ['literal', pickedAirports]]);
    map.setFilter('home-base', ['==', ['get', 'id'], homeBase ?? -1]);
  }, [isReady, pickedAirports, homeBase]);

  useEffect(() => {
    projectionRef.current = projection;
    const map = mapRef.current;
    if (isReady && map) {
      map.setProjection({ type: projection });
    }
  }, [isReady, projection]);

  return <div ref={containerRef} className="route-map" data-testid="route-map" />;
}

/** Adds the empty sources, the layers and the pointer interaction to a loaded map. */
function addLayers(
  map: MapLibreMap,
  polarRef: { current: PolarRouteLayer | null },
  routeLabels: Map<number, string>,
  handlersRef: {
    current: Pick<RouteMapProps, 'onAirportClick' | 'onRouteClick'>;
  },
): void {
  for (const id of SOURCES) {
    map.addSource(id, { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
  }
  const isHovered: ExpressionSpecification = ['boolean', ['feature-state', 'hover'], false];
  map.addLayer({
    id: 'routes',
    type: 'line',
    source: 'routes',
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': [
        'case',
        isHovered,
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
      'line-width': ['case', isHovered, ROUTE_WIDTH_PX.hovered, ROUTE_WIDTH_PX.normal * 2],
      'line-opacity': ['case', isHovered, ROUTE_OPACITY.hovered, ROUTE_OPACITY.normal * 1.6],
    },
  });
  map.addLayer({
    id: 'all-airports',
    type: 'circle',
    source: 'all-airports',
    paint: {
      'circle-radius': ['interpolate', ['linear'], ['zoom'], 1, 1.2, 6, 3.5],
      'circle-color': MAP_COLORS.airportMinor,
      'circle-opacity': 0.7,
    },
  });
  map.addLayer({
    id: 'network-airports',
    type: 'circle',
    source: 'network-airports',
    paint: {
      'circle-radius': ['interpolate', ['linear'], ['zoom'], 1, 2.5, 6, 5],
      'circle-color': MAP_COLORS.airport,
    },
  });
  map.addLayer({
    id: 'home-base',
    type: 'circle',
    source: 'all-airports',
    filter: ['==', ['get', 'id'], -1],
    paint: {
      'circle-radius': ['interpolate', ['linear'], ['zoom'], 1, 5, 6, 9],
      'circle-color': 'rgba(0,0,0,0)',
      'circle-stroke-color': MAP_COLORS.homeBase,
      'circle-stroke-width': 2,
    },
  });
  map.addLayer({
    id: 'picked-airports',
    type: 'circle',
    source: 'all-airports',
    filter: ['in', ['get', 'id'], ['literal', []]],
    paint: {
      'circle-radius': ['interpolate', ['linear'], ['zoom'], 1, 4, 6, 7],
      'circle-color': MAP_COLORS.picked,
    },
  });

  const popup = new Popup({ closeButton: false, closeOnClick: false, offset: 8 });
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
    polarRef.current?.setHoveredRoute(id);
    map.triggerRepaint();
  };

  /**
   * Finds the airport or route under the pointer; airports win. Airport dots
   * are only a few pixels wide, so the nearest one within a small box counts.
   */
  const hitTest = (event: MapMouseEvent) => {
    const { x, y } = event.point;
    const r = AIRPORT_HIT_RADIUS_PX;
    let airport: MapGeoJSONFeature | undefined;
    let nearest = Number.POSITIVE_INFINITY;
    for (const feature of map.queryRenderedFeatures(
      [
        [x - r, y - r],
        [x + r, y + r],
      ],
      { layers: ['picked-airports', 'network-airports', 'all-airports'] },
    )) {
      if (feature.geometry.type !== 'Point') {
        continue;
      }
      const at = map.project(feature.geometry.coordinates as [number, number]);
      const distance = Math.hypot(at.x - x, at.y - y);
      if (distance < nearest) {
        nearest = distance;
        airport = feature;
      }
    }
    if (airport) {
      const { id, iataCode, name, cityName } = airport.properties as {
        id: number;
        iataCode: string;
        name: string;
        cityName?: string;
      };
      return {
        airport: id,
        route: undefined,
        label: cityName ? `${iataCode} · ${name} (${cityName})` : `${iataCode} · ${name}`,
      };
    }
    const routeFeature = map.queryRenderedFeatures(event.point, { layers: ['routes'] })[0];
    const route =
      routeFeature?.id !== undefined
        ? Number(routeFeature.id)
        : polarRef.current?.pick(map, event.point);
    return {
      airport: undefined,
      route,
      label: route !== undefined ? routeLabels.get(route) : undefined,
    };
  };

  // One handler for all hover targets: MapLibre's per-layer events cannot see
  // the custom polar layer, which does its own hit test.
  map.on('mousemove', (event: MapMouseEvent) => {
    const hit = hitTest(event);
    setHoveredRoute(hit.route);
    if (hit.label) {
      map.getCanvas().style.cursor = 'pointer';
      popup.setLngLat(event.lngLat).setText(hit.label).addTo(map);
    } else {
      map.getCanvas().style.cursor = '';
      popup.remove();
    }
  });
  map.on('mouseout', () => {
    setHoveredRoute(undefined);
    popup.remove();
  });
  map.on('click', (event: MapMouseEvent) => {
    const hit = hitTest(event);
    if (hit.airport !== undefined) {
      handlersRef.current.onAirportClick?.(hit.airport);
    } else if (hit.route !== undefined) {
      handlersRef.current.onRouteClick?.(hit.route);
    }
  });
}
