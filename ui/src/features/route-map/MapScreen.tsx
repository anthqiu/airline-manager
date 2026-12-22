import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { RouteId } from '../../bindings/RouteId';
import { HelpButton } from '../../components/HelpButton';
import { AirportSearch } from '../../components/AirportSearch';
import {
  useAirports,
  useCompetitors,
  useRivalNetwork,
  useRouteNetwork,
  useRoutes,
} from '../../hooks/gameQueries';
import { errorMessage } from '../../services/errorMessage';
import { type MapMode, useUiStore } from '../../stores/uiStore';
import { AirportPanel } from './AirportPanel';
import { MarketPanel } from './MarketPanel';
import { MapLegend } from './MapLegend';
import { RouteInfoDialog } from './RouteInfoDialog';
import { type MapFocus, RouteMap } from './RouteMap';
import { routeStyleIndex } from './routeStyle';

/** Props of {@link MapScreen}. */
export type MapScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/** Map modes in the order of the mode switch. */
const MAP_MODES: MapMode[] = ['info', 'plan'];

/**
 * The world map (globe) with the player's network, in one of two modes. In
 * info mode, clicking an airport shows everything about it in the side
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
  const airlineName = useMemo(() => {
    const names = new Map((competitors.data ?? []).map((c) => [c.airline, c.name]));
    return (id: number) => names.get(id) ?? `#${id}`;
  }, [competitors.data]);

  if (network.isError || airports.isError) {
    return <div className="status">{errorMessage(network.error ?? airports.error)}</div>;
  }
  if (!network.data || !airports.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const isInfo = mode === 'info';
  const handleAirport = (airport: AirportId) => {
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
  const firstPick = airports.data.find((a) => a.id === picked[0]);
  const shownAirports = isInfo ? (infoAirport === null ? [] : [infoAirport]) : picked;
  return (
    <div className="map-screen">
      <RouteMap
        network={network.data}
        rivalNetwork={isShowingRivals ? (rivalNetwork.data ?? null) : null}
        airlineName={airlineName}
        routeStyles={routeStyles}
        airports={airports.data}
        pickedAirports={shownAirports}
        focusAirport={shownAirports.length === 1 ? shownAirports[0] : null}
        homeBase={overview.homeBase}
        projection="globe"
        focus={focus}
        onAirportClick={handleAirport}
        onRouteClick={isInfo ? setInfoRoute : openRoute}
        onRivalRouteClick={isInfo ? setInfoRoute : undefined}
        onError={setMapError}
      />
      <aside className="panel map-panel" data-tour="map-panel">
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
        <AirportSearch
          airports={airports.data}
          label={t('search')}
          onPick={(airport) => {
            setFocus({ lon: airport.lonDeg, lat: airport.latDeg, key: Date.now() });
            handleAirport(airport.id);
          }}
        />
        {isInfo ? (
          infoAirport === null ? (
            <>
              <h2>
                {t('mode.infoTitle')} <HelpButton topic="routes" />
              </h2>
              <p className="hint">{t('mode.infoHint')}</p>
            </>
          ) : (
            <AirportPanel
              airport={infoAirport}
              onRouteClick={setInfoRoute}
              onPlanFrom={handlePlanFrom}
              onClose={() => setInfoAirport(null)}
            />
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
        <label className="map-rivals-toggle">
          <input
            type="checkbox"
            checked={isShowingRivals}
            onChange={(event) => setShowingRivals(event.target.checked)}
          />
          {t('showRivals')}
        </label>
        <MapLegend isShowingRivals={isShowingRivals} />
      </div>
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
