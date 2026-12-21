import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { AirportSearch } from '../../components/AirportSearch';
import {
  useAirports,
  useCompetitors,
  useRivalNetwork,
  useRouteNetwork,
  useRoutes,
} from '../../hooks/gameQueries';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { MarketPanel } from './MarketPanel';
import { MapLegend } from './MapLegend';
import { type MapFocus, type MapProjection, RouteMap } from './RouteMap';
import { routeStyleIndex } from './routeStyle';

/** Props of {@link MapScreen}. */
export type MapScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/**
 * The world map with the player's network. Clicking airports in order plans
 * a route through them (two or more stops); clicking a route opens its detail. A search box
 * finds an airport, flies the camera there and picks it.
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
  const [projection, setProjection] = useState<MapProjection>('mercator');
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
  const firstPick = airports.data.find((a) => a.id === picked[0]);
  return (
    <div className="map-screen">
      <RouteMap
        network={network.data}
        rivalNetwork={isShowingRivals ? (rivalNetwork.data ?? null) : null}
        airlineName={airlineName}
        routeStyles={routeStyles}
        airports={airports.data}
        pickedAirports={picked}
        homeBase={overview.homeBase}
        projection={projection}
        focus={focus}
        onAirportClick={pickAirport}
        onRouteClick={openRoute}
        onError={setMapError}
      />
      <aside className="panel map-panel">
        <AirportSearch
          airports={airports.data}
          label={t('search')}
          onPick={(airport) => {
            setFocus({ lon: airport.lonDeg, lat: airport.latDeg, key: Date.now() });
            pickAirport(airport.id);
          }}
        />
        {picked.length >= 2 ? (
          <MarketPanel overview={overview} stops={picked} onClose={clearPick} />
        ) : (
          <>
            <h2>{t('title')}</h2>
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
      <div className="segmented map-projection" role="group" aria-label={t('projection.label')}>
        {(['mercator', 'globe'] as const).map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={projection === option}
            onClick={() => setProjection(option)}
          >
            {t(`projection.${option}`)}
          </button>
        ))}
      </div>
      <label className="map-rivals-toggle">
        <input
          type="checkbox"
          checked={isShowingRivals}
          onChange={(event) => setShowingRivals(event.target.checked)}
        />
        {t('showRivals')}
      </label>
      <MapLegend isShowingRivals={isShowingRivals} />
      {mapError && <div className="status">{mapError}</div>}
    </div>
  );
}
