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
import { useEffect, useMemo, useRef, useState } from 'react';
import type { AirlineId } from '../../bindings/AirlineId';
import type { AirportId } from '../../bindings/AirportId';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { AirportLinks } from '../../bindings/AirportLinks';
import type { AirportTrafficMap } from '../../bindings/AirportTrafficMap';
import type { FlightSchedule } from '../../bindings/FlightSchedule';
import type { RouteId } from '../../bindings/RouteId';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { AirportLabelOverlay, type LabelEmphasis, labelCandidates } from './airportLabels';
import {
  AIRPORT_RADIUS_PX,
  MAP_COLORS,
  NETWORK_AIRPORT_EXTRA_PX,
  ROUTE_OPACITY,
  RIVAL_ROUTE_STYLE,
  buildBaseStyle,
} from './mapStyle';
import { FlightOverlay } from './flightOverlay';
import { useLocale } from '../../hooks/useLocale';
import { type MapLayer, useUiStore } from '../../stores/uiStore';
import { formatCount } from '../../utils/format';
import { PolarRouteLayer, hexToRgb } from './polarRouteLayer';
import { registerOfflineBasemap } from './offlineBasemap';
import {
  DEFAULT_ROUTE_STYLE,
  ROUTE_HOVER_EXTRA_PX,
  ROUTE_PROFIT_COLORS,
  type RouteStyleInput,
  profitState,
  routeColorExpression,
  routeWidthExpression,
  routeWidthPx,
} from './routeStyle';
import {
  SUPPLY_COLORS,
  busyColorExpression,
  demandRadiusExpression,
  linkWidthPx,
} from './trafficStyle';
import {
  airportLinksToGeoJson,
  airportsToGeoJson,
  rivalNetworkToGeoJson,
  routeNetworkToGeoJson,
} from './routeNetworkToGeoJson';

/** Map projection offered by the map screen. */
export type MapProjection = 'mercator' | 'globe';

/** A place to move the camera to; a new `key` moves it again to the same place. */
export type MapFocus = {
  /** Longitude, degrees. */
  lon: number;
  /** Latitude, degrees. */
  lat: number;
  /** Changes on every request. */
  key: number;
  /** Lowest zoom to end at; by default close enough to tell airports apart. */
  minZoom?: number;
};

/** The live flights to draw. */
export type MapFlights = {
  /** The week's flights. */
  schedule: FlightSchedule;
  /** The player's airline, whose flights have their own colour. */
  player: AirlineId;
  /** {@link flightKey} of the selected flight, or `null`. */
  selected: string | null;
};

/** Props of {@link RouteMap}. */
export type RouteMapProps = {
  /** What to show. */
  layer: MapLayer;
  /** Traffic of every airport, for the airport view. */
  traffic?: AirportTrafficMap | null;
  /** Supply and demand links of the selected airport, for the airport view. */
  links?: AirportLinks | null;
  /** Live flights, for the flight view. */
  flights?: MapFlights | null;
  /** The player's network to draw. */
  network: RouteNetwork;
  /** Other airlines' routes, drawn thin underneath; `null` hides them. */
  rivalNetwork?: RouteNetwork | null;
  /** Airline names by ID, for the competitor layer's tooltips. */
  airlineName?: (id: number) => string;
  /** Frequency and last month's profit by route ID, for line width and colour. */
  routeStyles: Map<number, RouteStyleInput>;
  /** Every airport; those serving a city can be clicked. */
  airports: AirportInfo[];
  /** Airports the player has picked, highlighted. */
  pickedAirports: AirportId[];
  /** The player's home base, drawn with a ring; `null` before a game starts. */
  homeBase: AirportId | null;
  /** Projection to use; can change while the map is shown. */
  projection: MapProjection;
  /** Where to fly the camera, e.g. after a search. */
  focus?: MapFocus | null;
  /** Called when the player clicks an airport. */
  onAirportClick?: (airport: AirportId) => void;
  /**
   * The one airport selected on the map, or `null`. While one is selected,
   * routes that do not call at it are dimmed.
   */
  focusAirport?: AirportId | null;
  /** Called when the player clicks one of their routes. */
  onRouteClick?: (route: RouteId) => void;
  /** Called when the player clicks another airline's route (competitor layer shown). */
  onRivalRouteClick?: (route: RouteId) => void;
  /** Called when the player clicks an aircraft in the air, or `null` for the empty map. */
  onFlightClick?: (flight: ScheduledFlight | null) => void;
  /** Adds figures to an airport's tooltip. */
  describeAirport?: (airport: AirportId) => string | undefined;
  /** Tooltip of the link to an airport. */
  describeLink?: (airport: AirportId) => string | undefined;
  /** Tooltip of an aircraft in the air. */
  describeFlight?: (flight: ScheduledFlight) => string;
  /** Called with a message if the map fails to load. */
  onError?: (message: string) => void;
};

/** Whether a route line is the hovered one, from MapLibre feature state. */
/** Wait before the extra frame drawn once the map has settled, long enough for the last one to be shown. */
const EXTRA_FRAME_DELAY_MS = 150;
const IS_HOVERED: ExpressionSpecification = ['boolean', ['feature-state', 'hover'], false];

/** How far from an airport dot a click or hover still hits it. Unit: CSS pixels. */
const AIRPORT_HIT_RADIUS_PX = 6;

/** Zoom the camera flies to for a searched airport, at least. */
const FOCUS_ZOOM = 5;

/**
 * Shows the offline world basemap with airports and, by `layer`, the traffic
 * of every airport, the player's network or the aircraft in the air.
 *
 * Airport dots are sized by importance tier (world top 100, top 300, rest), with the player's airports
 * brighter and larger; picked airports are yellow and the home base has a
 * green ring. Route lines are as wide as their weekly frequency and coloured
 * by last month's result (green profit, red loss, grey not flown yet).
 * IATA codes are labelled with level of detail by importance tier.
 *
 * In the airport view, dots are sized by demand and coloured by flights, and
 * lines from the selected airport show demand (width) and supply (colour).
 * In the flight view, {@link FlightOverlay} draws the aircraft.
 *
 * @remarks
 * The map is created once; later changes to the props update the GeoJSON
 * sources, filters and labels in place, so the camera does not reset.
 */
export function RouteMap({
  layer,
  traffic = null,
  links = null,
  flights = null,
  network,
  rivalNetwork = null,
  airlineName = String,
  routeStyles,
  airports,
  pickedAirports,
  homeBase,
  projection,
  focus,
  onAirportClick,
  focusAirport = null,
  onRouteClick,
  onRivalRouteClick,
  onFlightClick,
  describeAirport,
  describeLink,
  describeFlight,
  onError,
}: RouteMapProps) {
  const locale = useLocale();
  const containerRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<MapLibreMap | null>(null);
  const labelsRef = useRef<AirportLabelOverlay | null>(null);
  const polarRef = useRef<PolarRouteLayer | null>(null);
  const routeLabelsRef = useRef(new Map<number, string>());
  const projectionRef = useRef(projection);
  const flightsRef = useRef<FlightOverlay | null>(null);
  const handlers: MapHandlers = {
    layer,
    onAirportClick,
    onRouteClick,
    onRivalRouteClick,
    onFlightClick,
    describeAirport,
    describeLink,
    describeFlight,
    onError,
  };
  const handlersRef = useRef(handlers);
  const [isReady, setIsReady] = useState(false);

  const networkAirports = useMemo(() => network.airports.map((a) => a.id), [network]);
  const emphasis = useMemo(() => {
    const marks = new Map<number, LabelEmphasis>(networkAirports.map((id) => [id, 'network']));
    if (homeBase !== null) {
      marks.set(homeBase, 'home');
    }
    for (const id of pickedAirports) {
      marks.set(id, 'picked');
    }
    return marks;
  }, [networkAirports, homeBase, pickedAirports]);

  useEffect(() => {
    handlersRef.current = handlers;
  });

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
        const saved = useUiStore.getState().mapView;
        map = new MapLibreMap({
          container,
          style: buildBaseStyle(),
          center: saved?.center ?? [20, 25],
          zoom: saved?.zoom ?? 1.4,
          bearing: saved?.bearing ?? 0,
          pitch: saved?.pitch ?? 0,
          minZoom: 0.5,
          maxZoom: 9,
          attributionControl: false,
          renderWorldCopies: true,
        });
        mapRef.current = map;
        map.addControl(new NavigationControl({ showCompass: true }), 'top-right');
        // Remember the camera so the map comes back as it was left.
        const saveView = () => {
          if (map) {
            const { lng, lat } = map.getCenter();
            useUiStore.getState().setMapView({
              center: [lng, lat],
              zoom: map.getZoom(),
              bearing: map.getBearing(),
              pitch: map.getPitch(),
            });
          }
        };
        map.on('moveend', saveView);
        // WebKitGTK can show the canvas one frame late, which hid the last change
        // until the map moved. Draw one more frame shortly after each change has settled.
        let isExtraFrame = false;
        map.on('data', () => {
          isExtraFrame = false;
        });
        map.on('idle', () => {
          isExtraFrame = !isExtraFrame;
          if (isExtraFrame) {
            window.setTimeout(() => mapRef.current?.triggerRepaint(), EXTRA_FRAME_DELAY_MS);
          }
        });
        map.on('error', (event: ErrorEvent) => handlersRef.current.onError?.(event.error.message));
        map.on('style.load', () => {
          if (map) {
            map.setProjection({ type: projectionRef.current });
            addLayers(map, polarRef, flightsRef, routeLabelsRef.current, handlersRef);
            labelsRef.current = new AirportLabelOverlay(map);
            flightsRef.current = new FlightOverlay(map);
            setIsReady(true);
          }
        });
      })
      .catch((error: unknown) => handlersRef.current.onError?.(String(error)));

    return () => {
      isDisposed = true;
      labelsRef.current?.remove();
      labelsRef.current = null;
      flightsRef.current?.remove();
      flightsRef.current = null;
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
    const routes = routeNetworkToGeoJson(network, routeStyles);
    (map.getSource('routes') as GeoJSONSource).setData(routes);
    routeLabelsRef.current.clear();
    for (const feature of routes.features) {
      const { id, origin, destination, distanceKm } = feature.properties;
      routeLabelsRef.current.set(
        id,
        `${origin} – ${destination} · ${formatCount(distanceKm, locale)} km`,
      );
    }
  }, [isReady, network, routeStyles, locale]);

  // Parts of routes or links over a polar cap, which the line layers cannot draw.
  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    if (map.getLayer('polar-routes')) {
      map.removeLayer('polar-routes');
    }
    polarRef.current = null;
    if (layer === 'flights') {
      return;
    }
    const linkById = new Map((links?.links ?? []).map((link) => [link.airport, link]));
    const polar =
      layer === 'routes'
        ? new PolarRouteLayer(network.routes, (id) => {
            const style = routeStyles.get(id) ?? DEFAULT_ROUTE_STYLE;
            return {
              rgb: hexToRgb(ROUTE_PROFIT_COLORS[profitState(style.profitCents)]),
              widthPx: routeWidthPx(style.weeklyRoundTrips),
            };
          })
        : new PolarRouteLayer(
            [...linkById.values()].map(({ airport, polarParts }) => ({ id: airport, polarParts })),
            (id) => {
              const link = linkById.get(id);
              return {
                rgb: hexToRgb(SUPPLY_COLORS[link?.supply ?? 'unserved']),
                widthPx: linkWidthPx(link?.demandLevel ?? 0),
              };
            },
          );
    polarRef.current = polar;
    map.addLayer(polar, 'all-airports');
  }, [isReady, layer, network, links, routeStyles]);

  useEffect(() => {
    const map = mapRef.current;
    if (isReady && map) {
      (map.getSource('links') as GeoJSONSource).setData(airportLinksToGeoJson(links));
    }
  }, [isReady, links]);

  useEffect(() => {
    const map = mapRef.current;
    if (isReady && map) {
      showLayer(map, layer);
    }
  }, [isReady, layer]);

  // While links are shown, fade the airports they do not reach.
  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    const linked =
      layer === 'airports' && links?.links.length
        ? [links.airport, ...links.links.map((l) => l.airport)]
        : null;
    map.setPaintProperty(
      'all-airports',
      'circle-opacity',
      linked ? ['case', ['in', ['get', 'id'], ['literal', linked]], 0.9, 0.2] : 0.8,
    );
  }, [isReady, layer, links]);

  useEffect(() => {
    if (isReady && flights) {
      flightsRef.current?.setSchedule(flights.schedule, flights.player);
      flightsRef.current?.setSelected(flights.selected);
    } else {
      flightsRef.current?.setSchedule(null, 0);
    }
  }, [isReady, flights]);

  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    const rivals = rivalNetwork ?? { airports: [], routes: [] };
    (map.getSource('rival-routes') as GeoJSONSource).setData(
      rivalNetworkToGeoJson(rivals, airlineName),
    );
  }, [isReady, rivalNetwork, airlineName]);

  // Dim the routes that do not call at the selected airport.
  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    const through = (n: RouteNetwork | null) =>
      new Set(
        (n?.routes ?? [])
          .filter((r) => focusAirport !== null && r.stops.includes(focusAirport))
          .map((r) => r.id),
      );
    const opacity = (kept: Set<number>, normal: number): number | ExpressionSpecification =>
      focusAirport === null
        ? normal
        : ['case', ['in', ['id'], ['literal', [...kept]]], normal, ROUTE_OPACITY.dimmed];
    const own = through(network);
    const rival = through(rivalNetwork);
    map.setPaintProperty('routes', 'line-opacity', [
      'case',
      IS_HOVERED,
      ROUTE_OPACITY.hovered,
      opacity(own, ROUTE_OPACITY.normal),
    ]);
    map.setPaintProperty('rival-routes', 'line-opacity', opacity(rival, RIVAL_ROUTE_STYLE.opacity));
    polarRef.current?.setKeptRoutes(focusAirport === null || layer !== 'routes' ? null : own);
    map.triggerRepaint();
  }, [isReady, layer, network, rivalNetwork, routeStyles, focusAirport]);

  useEffect(() => {
    const map = mapRef.current;
    if (isReady && map) {
      (map.getSource('all-airports') as GeoJSONSource).setData(
        airportsToGeoJson(airports, traffic),
      );
    }
  }, [isReady, airports, traffic]);

  useEffect(() => {
    labelsRef.current?.setCandidates(labelCandidates(airports, emphasis));
  }, [isReady, airports, emphasis]);

  useEffect(() => {
    const map = mapRef.current;
    if (!isReady || !map) {
      return;
    }
    map.setFilter('network-airports', ['in', ['get', 'id'], ['literal', networkAirports]]);
    map.setFilter('picked-airports', ['in', ['get', 'id'], ['literal', pickedAirports]]);
    map.setFilter('home-base', ['==', ['get', 'id'], homeBase ?? -1]);
  }, [isReady, networkAirports, pickedAirports, homeBase]);

  useEffect(() => {
    projectionRef.current = projection;
    const map = mapRef.current;
    if (isReady && map) {
      map.setProjection({ type: projection });
    }
  }, [isReady, projection]);

  useEffect(() => {
    const map = mapRef.current;
    if (isReady && map && focus) {
      map.flyTo({
        center: [focus.lon, focus.lat],
        zoom: Math.max(map.getZoom(), focus.minZoom ?? FOCUS_ZOOM),
      });
    }
  }, [isReady, focus]);

  return <div ref={containerRef} className="route-map" data-testid="route-map" />;
}

/** What is under the pointer: at most one target, and its tooltip. */
type MapHit = {
  flight?: ScheduledFlight;
  airport?: AirportId;
  route?: RouteId;
  rivalRoute?: RouteId;
  label?: string;
};

/** Circle radius by importance tier, interpolated over zoom, plus `extra` pixels. */
function airportRadius(extra: number): ExpressionSpecification {
  const bySize = (zoomIndex: 0 | 1): ExpressionSpecification => [
    'match',
    ['get', 'tier'],
    'world_top',
    AIRPORT_RADIUS_PX.world_top[zoomIndex] + extra,
    'world_major',
    AIRPORT_RADIUS_PX.world_major[zoomIndex] + extra,
    AIRPORT_RADIUS_PX.other[zoomIndex] + extra,
  ];
  return ['interpolate', ['linear'], ['zoom'], 1, bySize(0), 6, bySize(1)];
}

/** What the map's pointer handlers need from the latest props. */
type MapHandlers = Pick<
  RouteMapProps,
  | 'layer'
  | 'onAirportClick'
  | 'onRouteClick'
  | 'onRivalRouteClick'
  | 'onFlightClick'
  | 'describeAirport'
  | 'describeLink'
  | 'describeFlight'
  | 'onError'
>;

/**
 * Shows the line layers of a view and styles the airport dots for it: by
 * demand and flights in the airport view, by importance tier otherwise.
 */
function showLayer(map: MapLibreMap, layer: MapLayer): void {
  const isAirports = layer === 'airports';
  for (const id of ['routes', 'rival-routes']) {
    map.setLayoutProperty(id, 'visibility', layer === 'routes' ? 'visible' : 'none');
  }
  map.setLayoutProperty('links', 'visibility', isAirports ? 'visible' : 'none');
  const radius = isAirports ? demandRadiusExpression : airportRadius;
  map.setPaintProperty('all-airports', 'circle-radius', radius(0));
  map.setPaintProperty(
    'all-airports',
    'circle-color',
    isAirports ? busyColorExpression() : tierColorExpression(),
  );
  // In the airport view these layers only ring the dots, so the colours stay readable.
  const clear = 'rgba(0,0,0,0)';
  map.setPaintProperty(
    'network-airports',
    'circle-radius',
    radius(isAirports ? 0 : NETWORK_AIRPORT_EXTRA_PX),
  );
  map.setPaintProperty('network-airports', 'circle-color', isAirports ? clear : MAP_COLORS.airport);
  map.setPaintProperty(
    'network-airports',
    'circle-stroke-color',
    isAirports ? MAP_COLORS.airport : MAP_COLORS.ocean,
  );
  map.setPaintProperty('home-base', 'circle-radius', radius(isAirports ? 2.5 : 4));
  map.setPaintProperty('picked-airports', 'circle-radius', radius(2.5));
  map.setPaintProperty('picked-airports', 'circle-color', isAirports ? clear : MAP_COLORS.picked);
  map.setPaintProperty('picked-airports', 'circle-stroke-width', isAirports ? 2.5 : 0);
}

/** Dot colour by importance tier. */
function tierColorExpression(): ExpressionSpecification {
  return [
    'match',
    ['get', 'tier'],
    'world_top',
    MAP_COLORS.airportTop,
    'world_major',
    MAP_COLORS.airportMajor,
    MAP_COLORS.airportMinor,
  ];
}

/** Adds the empty sources, the layers and the pointer interaction to a loaded map. */
function addLayers(
  map: MapLibreMap,
  polarRef: { current: PolarRouteLayer | null },
  flightsRef: { current: FlightOverlay | null },
  routeLabels: Map<number, string>,
  handlersRef: { current: MapHandlers },
): void {
  for (const id of ['links', 'rival-routes', 'routes', 'all-airports']) {
    map.addSource(id, { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
  }
  const isHovered = IS_HOVERED;
  map.addLayer({
    id: 'links',
    type: 'line',
    source: 'links',
    layout: { 'line-cap': 'round', 'line-join': 'round', visibility: 'none' },
    paint: {
      'line-color': ['get', 'color'],
      'line-width': ['get', 'widthPx'],
      'line-opacity': ROUTE_OPACITY.normal,
    },
  });
  map.addLayer({
    id: 'rival-routes',
    type: 'line',
    source: 'rival-routes',
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': MAP_COLORS.rivalRoute,
      'line-width': RIVAL_ROUTE_STYLE.widthPx,
      'line-opacity': RIVAL_ROUTE_STYLE.opacity,
    },
  });
  map.addLayer({
    id: 'routes',
    type: 'line',
    source: 'routes',
    layout: { 'line-cap': 'round', 'line-join': 'round' },
    paint: {
      'line-color': ['case', isHovered, MAP_COLORS.routeHover, routeColorExpression()],
      'line-width': [
        'case',
        isHovered,
        ['+', routeWidthExpression(), ROUTE_HOVER_EXTRA_PX],
        routeWidthExpression(),
      ],
      'line-opacity': ['case', isHovered, ROUTE_OPACITY.hovered, ROUTE_OPACITY.normal],
    },
  });
  map.addLayer({
    id: 'all-airports',
    type: 'circle',
    source: 'all-airports',
    // Small dots on top of big ones, so that none is hidden.
    layout: { 'circle-sort-key': ['-', 0, ['get', 'demandLevel']] },
    paint: {
      'circle-radius': airportRadius(0),
      'circle-color': tierColorExpression(),
      'circle-opacity': 0.8,
    },
  });
  map.addLayer({
    id: 'network-airports',
    type: 'circle',
    source: 'all-airports',
    filter: ['in', ['get', 'id'], ['literal', []]],
    paint: {
      'circle-radius': airportRadius(NETWORK_AIRPORT_EXTRA_PX),
      'circle-color': MAP_COLORS.airport,
      'circle-stroke-color': MAP_COLORS.ocean,
      'circle-stroke-width': 1,
    },
  });
  map.addLayer({
    id: 'home-base',
    type: 'circle',
    source: 'all-airports',
    filter: ['==', ['get', 'id'], -1],
    paint: {
      'circle-radius': airportRadius(4),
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
      'circle-radius': airportRadius(2.5),
      'circle-color': MAP_COLORS.picked,
      'circle-stroke-color': MAP_COLORS.picked,
      'circle-stroke-width': 0,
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
   * Aircraft in the air win over both.
   */
  const hitTest = (event: MapMouseEvent): MapHit => {
    const { x, y } = event.point;
    const handlers = handlersRef.current;
    const flight = handlers.layer === 'flights' ? flightsRef.current?.pick(event.point) : undefined;
    if (flight) {
      return { flight, label: handlers.describeFlight?.(flight) };
    }
    const r = AIRPORT_HIT_RADIUS_PX;
    let airport: MapGeoJSONFeature | undefined;
    let nearest = Number.POSITIVE_INFINITY;
    for (const feature of map.queryRenderedFeatures(
      [
        [x - r, y - r],
        [x + r, y + r],
      ],
      { layers: ['all-airports'] },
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
      const label = cityName ? `${iataCode} · ${name} (${cityName})` : `${iataCode} · ${name}`;
      const figures = handlers.describeAirport?.(id);
      return { airport: id, label: figures ? `${label} · ${figures}` : label };
    }
    if (handlers.layer === 'flights') {
      return {};
    }
    if (handlers.layer === 'airports') {
      const link = map.queryRenderedFeatures(event.point, { layers: ['links'] })[0];
      const other =
        link?.id !== undefined ? Number(link.id) : polarRef.current?.pick(map, event.point);
      return { label: other === undefined ? undefined : handlers.describeLink?.(other) };
    }
    const routeFeature = map.queryRenderedFeatures(event.point, { layers: ['routes'] })[0];
    const route =
      routeFeature?.id !== undefined
        ? Number(routeFeature.id)
        : polarRef.current?.pick(map, event.point);
    if (route === undefined) {
      const rival = map.queryRenderedFeatures(event.point, { layers: ['rival-routes'] })[0];
      const airline = (rival?.properties as { airline?: string } | undefined)?.airline;
      return {
        rivalRoute: rival?.id !== undefined ? Number(rival.id) : undefined,
        label: airline,
      };
    }
    return { route, label: routeLabels.get(route) };
  };

  // One handler for all hover targets: MapLibre's per-layer events cannot see
  // the custom polar layer, which does its own hit test.
  map.on('mousemove', (event: MapMouseEvent) => {
    const hit = hitTest(event);
    setHoveredRoute(hit.route);
    if (hit.label) {
      // A link between airports only has a tooltip.
      const isLink = handlersRef.current.layer === 'airports' && hit.airport === undefined;
      map.getCanvas().style.cursor = isLink ? '' : 'pointer';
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
    if (hit.flight) {
      handlersRef.current.onFlightClick?.(hit.flight);
    } else if (hit.airport !== undefined) {
      handlersRef.current.onAirportClick?.(hit.airport);
    } else if (hit.route !== undefined) {
      handlersRef.current.onRouteClick?.(hit.route);
    } else if (hit.rivalRoute !== undefined) {
      handlersRef.current.onRivalRouteClick?.(hit.rivalRoute);
    } else if (handlersRef.current.layer === 'flights') {
      handlersRef.current.onFlightClick?.(null);
    }
  });
}
