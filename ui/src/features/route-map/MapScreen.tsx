import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { useAirports, useRouteNetwork } from '../../hooks/gameQueries';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { MarketPanel } from './MarketPanel';
import { type MapProjection, RouteMap } from './RouteMap';

/** Props of {@link MapScreen}. */
export type MapScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/**
 * The world map with the player's network. Clicking two airports opens the
 * market between them; clicking a route opens its detail.
 */
export function MapScreen({ overview }: MapScreenProps) {
  const { t } = useTranslation('map');
  const network = useRouteNetwork();
  const airports = useAirports();
  const picked = useUiStore((s) => s.pickedAirports);
  const pickAirport = useUiStore((s) => s.pickAirport);
  const clearPick = useUiStore((s) => s.clearPick);
  const openRoute = useUiStore((s) => s.openRoute);
  const [projection, setProjection] = useState<MapProjection>('mercator');
  const [mapError, setMapError] = useState<string | null>(null);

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
        airports={airports.data}
        pickedAirports={picked}
        homeBase={overview.homeBase}
        projection={projection}
        onAirportClick={pickAirport}
        onRouteClick={openRoute}
        onError={setMapError}
      />
      <aside className="panel map-panel">
        {picked.length === 2 ? (
          <MarketPanel
            overview={overview}
            origin={picked[0]}
            destination={picked[1]}
            onClose={clearPick}
          />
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
      {mapError && <div className="status">{mapError}</div>}
    </div>
  );
}
