import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { BuildInfo } from './bindings/BuildInfo';
import { MapStatsPanel } from './features/route-map/MapStatsPanel';
import { RouteMap, type MapProjection } from './features/route-map/RouteMap';
import { useRouteNetwork } from './hooks/useRouteNetwork';
import { coreApi } from './services/coreApi';

/**
 * Root component of the M0 prototype: a full-window route map with an
 * overlay panel.
 */
export default function App() {
  const { t } = useTranslation();
  if (!coreApi.isAvailable()) {
    return <div className="status">{t('notInTauri')}</div>;
  }
  return <PrototypeScreen />;
}

function PrototypeScreen() {
  const { t } = useTranslation();
  const networkState = useRouteNetwork();
  const [projection, setProjection] = useState<MapProjection>('mercator');
  const [buildInfo, setBuildInfo] = useState<BuildInfo | null>(null);
  const [mapError, setMapError] = useState<string | null>(null);

  useEffect(() => {
    coreApi.getBuildInfo().then(setBuildInfo, () => setBuildInfo(null));
  }, []);

  if (networkState.status === 'loading') {
    return <div className="status">{t('loading')}</div>;
  }
  if (networkState.status === 'error') {
    return <div className="status">{t('loadError', { message: networkState.message })}</div>;
  }
  return (
    <div className="app">
      <RouteMap network={networkState.network} projection={projection} onError={setMapError} />
      <MapStatsPanel
        network={networkState.network}
        loadMs={networkState.loadMs}
        buildInfo={buildInfo}
        projection={projection}
        onProjectionChange={setProjection}
      />
      {mapError && <div className="status">{t('loadError', { message: mapError })}</div>}
      <div className="attribution">{t('attribution')}</div>
    </div>
  );
}
