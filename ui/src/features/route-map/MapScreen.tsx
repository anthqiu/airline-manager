import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { RouteId } from '../../bindings/RouteId';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { HelpButton } from '../../components/HelpButton';
import { AirportSearch } from '../../components/AirportSearch';
import {
  useAirportLinks,
  useAirports,
  useAirportTraffic,
  useCompetitors,
  useFlightSchedule,
  useRivalNetwork,
  useRouteNetwork,
  useRoutes,
} from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { useFlightClock } from '../../stores/flightClockStore';
import { type MapLayer, type MapMode, useUiStore } from '../../stores/uiStore';
import { formatCount } from '../../utils/format';
import { AirportBoard } from './AirportBoard';
import { AirportLinksList } from './AirportLinksList';
import { AirportPanel } from './AirportPanel';
import { FlightPanel } from './FlightPanel';
import { FlightTimeline } from './FlightTimeline';
import {
  airborneFraction,
  flightEnds,
  flightKey,
  flightPoints,
  pointAlong,
} from './flightPosition';
import { MarketPanel } from './MarketPanel';
import { MapLegend } from './MapLegend';
import { RouteInfoDialog } from './RouteInfoDialog';
import { type MapFlights, type MapFocus, RouteMap } from './RouteMap';
import { routeStyleIndex } from './routeStyle';

/** Props of {@link MapScreen}. */
export type MapScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/** Map modes in the order of the mode switch. */
const MAP_MODES: MapMode[] = ['info', 'plan'];

/** What the map can show, in the order of the switch. */
const MAP_LAYERS: MapLayer[] = ['airports', 'routes', 'flights'];

/**
 * The world map (globe). The switch at the top chooses what it shows: every
 * airport's traffic and demand, with supply and demand links from a selected
 * one; the player's route network; or the aircraft in the air by the weekly
 * schedule, with a time bar, a panel per flight and an airport board.
 *
 * Over airports and routes, the map has two modes. In info mode, clicking an airport shows everything about it in the side
 * panel and clicking a route, the player's or a competitor's, opens its
 * popup. In plan mode, clicking airports in order plans a new route through
 * them, and clicking one of the player's routes opens its detail. A search
 * box finds an airport and flies the camera there.
 */
export function MapScreen({ overview }: MapScreenProps) {
  const { t } = useTranslation('map');
  const network = useRouteNetwork();
  const airports = useAirports();
  const routes = useRoutes();
  const picked = useUiStore((s) => s.pickedAirports);
  const pickAirport = useUiStore((s) => s.pickAirport);
  const clearPick = useUiStore((s) => s.clearPick);
  const openRoute = useUiStore((s) => s.openRoute);
  const mode = useUiStore((s) => s.mapMode);
  const setMode = useUiStore((s) => s.setMapMode);
  const [infoAirport, setInfoAirport] = useState<AirportId | null>(null);
  const [infoRoute, setInfoRoute] = useState<RouteId | null>(null);
  const [mapError, setMapError] = useState<string | null>(null);
  const [focus, setFocus] = useState<MapFocus | null>(null);
  const routeStyles = useMemo(() => routeStyleIndex(routes.data ?? []), [routes.data]);
  const isShowingRivals = useUiStore((s) => s.isShowingRivals);
  const setShowingRivals = useUiStore((s) => s.setShowingRivals);
  const rivalNetwork = useRivalNetwork(isShowingRivals);
  const competitors = useCompetitors();
  const locale = useLocale();
  const layer = useUiStore((s) => s.mapLayer);
  const setLayer = useUiStore((s) => s.setMapLayer);
  const isShowingRivalFlights = useUiStore((s) => s.isShowingRivalFlights);
  const setShowingRivalFlights = useUiStore((s) => s.setShowingRivalFlights);
  const [flightSelection, setFlightSelection] = useState<string | null>(null);
  const isFlights = layer === 'flights';
  const shownAirports = useMemo(
    () => (mode === 'info' ? (infoAirport === null ? [] : [infoAirport]) : picked),
    [mode, infoAirport, picked],
  );
  const focusAirport = shownAirports.length === 1 ? shownAirports[0] : null;
  const traffic = useAirportTraffic(layer === 'airports');
  const linksQuery = useAirportLinks(layer === 'airports' ? focusAirport : null);
  const links = layer === 'airports' ? (linksQuery.data ?? null) : null;
  const schedule = useFlightSchedule(isFlights, isShowingRivalFlights);
  const airportById = useMemo(
    () => new Map((airports.data ?? []).map((a) => [a.id, a])),
    [airports.data],
  );
  const airportOf = (id: AirportId): AirportInfo | undefined => airportById.get(id);
  const flights = useMemo<MapFlights | null>(
    () =>
      isFlights && schedule.data
        ? { schedule: schedule.data, player: overview.airline, selected: flightSelection }
        : null,
    [isFlights, schedule.data, overview.airline, flightSelection],
  );
  const flight = useMemo(
    () => flights?.schedule.flights.find((f) => flightKey(f) === flights.selected) ?? null,
    [flights],
  );
  const airlineName = useMemo(() => {
    const names = new Map((competitors.data ?? []).map((c) => [c.airline, c.name]));
    return (id: number) => names.get(id) ?? `#${id}`;
  }, [competitors.data]);

  const failed = [network, airports, traffic, linksQuery, schedule].find((q) => q.isError);
  if (failed) {
    return <div className="status">{errorMessage(failed.error)}</div>;
  }
  if (!network.data || !airports.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const isInfo = mode === 'info';
  const handleAirport = (airport: AirportId) => {
    setFlightSelection(null);
    if (isInfo) {
      setInfoAirport(airport);
    } else {
      pickAirport(airport);
    }
  };
  const handlePlanFrom = (airport: AirportId) => {
    setMode('plan');
    clearPick();
    pickAirport(airport);
  };
  /** Selects a flight from a list and brings it (or where it leaves from) into view. */
  const handleListedFlight = (chosen: ScheduledFlight) => {
    setFlightSelection(flightKey(chosen));
    if (schedule.data) {
      const fraction = airborneFraction(chosen, useFlightClock.getState().minute) ?? 0;
      const [lon, lat] = pointAlong(flightPoints(chosen, schedule.data.paths), fraction);
      setFocus({ lon, lat, key: Date.now(), minZoom: 0 });
    }
  };
  const describeFlight = (hovered: ScheduledFlight) => {
    if (!schedule.data) {
      return '';
    }
    const { from, to } = flightEnds(hovered, schedule.data.paths);
    const codes = [from, to].map((id) => airportOf(id)?.iataCode ?? `#${id}`).join(' → ');
    return [codes, airlineName(hovered.airline), hovered.aircraftTypeCode]
      .filter(Boolean)
      .join(' · ');
  };
  const describeAirport = (id: AirportId) => {
    const row =
      layer === 'airports' ? traffic.data?.airports.find((a) => a.airport === id) : undefined;
    return (
      row &&
      t('traffic.tooltip', {
        movements: formatCount(row.weeklyMovements, locale),
        demand: formatCount(row.cityMonthlyDemand, locale),
      })
    );
  };
  const describeLink = (id: AirportId) => {
    const link = links?.links.find((l) => l.airport === id);
    return (
      link &&
      t('links.tooltip', {
        from: airportOf(links?.airport ?? id)?.iataCode,
        to: airportOf(id)?.iataCode,
        demand: formatCount(link.monthlyDemand, locale),
        seats: formatCount(link.monthlySeats, locale),
        supply: t(`supply.${link.supply}`),
      })
    );
  };
  const firstPick = airports.data.find((a) => a.id === picked[0]);
  const boardAirport = infoAirport === null ? undefined : airportOf(infoAirport);
  return (
    <div className="map-screen">
      <RouteMap
        layer={layer}
        traffic={traffic.data ?? null}
        links={links}
        flights={flights}
        network={network.data}
        rivalNetwork={isShowingRivals ? (rivalNetwork.data ?? null) : null}
        airlineName={airlineName}
        routeStyles={routeStyles}
        airports={airports.data}
        pickedAirports={shownAirports}
        focusAirport={focusAirport}
        homeBase={overview.homeBase}
        projection="globe"
        focus={focus}
        onAirportClick={handleAirport}
        onRouteClick={isInfo ? setInfoRoute : openRoute}
        onRivalRouteClick={isInfo ? setInfoRoute : undefined}
        onFlightClick={(clicked) => setFlightSelection(clicked && flightKey(clicked))}
        describeAirport={describeAirport}
        describeLink={describeLink}
        describeFlight={describeFlight}
        onError={setMapError}
      />
      <aside className="panel map-panel" data-tour="map-panel">
        {!isFlights && (
          <div className="segmented map-mode" role="group" aria-label={t('mode.label')}>
            {MAP_MODES.map((option) => (
              <button
                key={option}
                type="button"
                aria-pressed={mode === option}
                onClick={() => setMode(option)}
              >
                {t(`mode.${option}`)}
              </button>
            ))}
          </div>
        )}
        <AirportSearch
          airports={airports.data}
          label={t('search')}
          onPick={(airport) => {
            setFocus({ lon: airport.lonDeg, lat: airport.latDeg, key: Date.now() });
            handleAirport(airport.id);
          }}
        />
        {isFlights ? (
          !schedule.data ? (
            <p className="hint">{t('common:loading')}</p>
          ) : flight ? (
            <FlightPanel
              flight={flight}
              schedule={schedule.data}
              airportOf={airportOf}
              airlineName={airlineName(flight.airline)}
              onRouteClick={setInfoRoute}
              onAirportClick={handleAirport}
              onClose={() => setFlightSelection(null)}
            />
          ) : boardAirport ? (
            <AirportBoard
              key={boardAirport.id}
              airport={boardAirport}
              schedule={schedule.data}
              airportOf={airportOf}
              airlineName={airlineName}
              onFlightClick={handleListedFlight}
              onClose={() => setInfoAirport(null)}
            />
          ) : (
            <>
              <h2>
                {t('flights.title')} <HelpButton topic="map_views" />
              </h2>
              <p className="hint">{t('flights.hint')}</p>
            </>
          )
        ) : isInfo ? (
          infoAirport === null ? (
            <>
              <h2>
                {t(layer === 'airports' ? 'traffic.title' : 'mode.infoTitle')}{' '}
                <HelpButton topic={layer === 'airports' ? 'map_views' : 'routes'} />
              </h2>
              <p className="hint">{t(layer === 'airports' ? 'traffic.hint' : 'mode.infoHint')}</p>
            </>
          ) : (
            <AirportPanel
              airport={infoAirport}
              onRouteClick={setInfoRoute}
              onPlanFrom={handlePlanFrom}
              onClose={() => setInfoAirport(null)}
            >
              {links && links.airport === infoAirport && (
                <AirportLinksList
                  key={infoAirport}
                  links={links}
                  airportOf={airportOf}
                  onAirportClick={handleAirport}
                />
              )}
            </AirportPanel>
          )
        ) : picked.length >= 2 ? (
          <MarketPanel overview={overview} stops={picked} onClose={clearPick} />
        ) : (
          <>
            <h2>
              {t('title')} <HelpButton topic="routes" />
            </h2>
            <p className="hint">
              {firstPick
                ? t('pickSecond', { code: firstPick.iataCode, name: firstPick.name })
                : t('pickFirst')}
            </p>
            {firstPick && (
              <button type="button" onClick={clearPick}>
                {t('clearPick')}
              </button>
            )}
          </>
        )}
      </aside>
      <div className="map-corner">
        <div className="segmented map-layers" role="group" aria-label={t('layer.label')}>
          {MAP_LAYERS.map((option) => (
            <button
              key={option}
              type="button"
              aria-pressed={layer === option}
              onClick={() => setLayer(option)}
            >
              {t(`layer.${option}`)}
            </button>
          ))}
        </div>
        {layer !== 'airports' && (
          <label className="map-rivals-toggle">
            <input
              type="checkbox"
              checked={isFlights ? isShowingRivalFlights : isShowingRivals}
              onChange={(event) =>
                (isFlights ? setShowingRivalFlights : setShowingRivals)(event.target.checked)
              }
            />
            {t(isFlights ? 'showRivalFlights' : 'showRivals')}
          </label>
        )}
        <MapLegend
          layer={layer}
          isShowingRivals={isFlights ? isShowingRivalFlights : isShowingRivals}
          bounds={
            traffic.data
              ? { busy: traffic.data.busyBounds, demand: traffic.data.demandBounds }
              : null
          }
          hasLinks={links !== null}
        />
      </div>
      {isFlights && schedule.data && <FlightTimeline flights={schedule.data.flights} />}
      {infoRoute !== null && (
        <RouteInfoDialog
          route={infoRoute}
          onOpenDetail={(route) => {
            setInfoRoute(null);
            openRoute(route);
          }}
          onClose={() => setInfoRoute(null)}
        />
      )}
      {mapError && <div className="status">{mapError}</div>}
    </div>
  );
}
