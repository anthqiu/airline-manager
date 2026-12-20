import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { BuildInfo } from '../../bindings/BuildInfo';
import type { DeterminismReport } from '../../bindings/DeterminismReport';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import { useFrameRate } from '../../hooks/useFrameRate';
import { coreApi } from '../../services/coreApi';
import { describeError } from '../../services/describeError';
import type { MapProjection } from './RouteMap';

/** Turns run by the determinism check; matches the CI check in `sim-cli`. */
const DETERMINISM_TURNS = 60;

/** Props of {@link MapStatsPanel}. */
export type MapStatsPanelProps = {
  /** Network currently drawn on the map. */
  network: RouteNetwork;
  /** Time the network query took, in milliseconds. */
  loadMs: number;
  /** Build information, once loaded. */
  buildInfo: BuildInfo | null;
  /** Current map projection. */
  projection: MapProjection;
  /** Called when the player picks another projection. */
  onProjectionChange: (projection: MapProjection) => void;
};

/**
 * Overlay panel of the map screen: network size, frame rate, projection
 * switch and the determinism check.
 */
export function MapStatsPanel({
  network,
  loadMs,
  buildInfo,
  projection,
  onProjectionChange,
}: MapStatsPanelProps) {
  const { t } = useTranslation();
  const fps = useFrameRate();
  const [report, setReport] = useState<DeterminismReport | null>(null);
  const [isRunning, setIsRunning] = useState(false);
  const [checkError, setCheckError] = useState<string | null>(null);
  const arcPoints = network.routes.reduce(
    (sum, route) =>
      sum + [...route.pathParts, ...route.polarParts].reduce((n, part) => n + part.length, 0),
    0,
  );

  const handleRunCheck = () => {
    setIsRunning(true);
    setCheckError(null);
    coreApi
      .runDeterminismCheck(DETERMINISM_TURNS)
      .then(setReport)
      .catch((error: unknown) => setCheckError(describeError(error)))
      .finally(() => setIsRunning(false));
  };

  return (
    <aside className="panel">
      <h1>{t('appTitle')}</h1>
      <p className="subtitle">{t('milestone')}</p>
      <dl className="stats">
        <dt>{t('stats.routes')}</dt>
        <dd>{network.routes.length.toLocaleString()}</dd>
        <dt>{t('stats.airports')}</dt>
        <dd>{network.airports.length.toLocaleString()}</dd>
        <dt>{t('stats.arcPoints')}</dt>
        <dd>{arcPoints.toLocaleString()}</dd>
        <dt>{t('stats.loadTime')}</dt>
        <dd>{Math.round(loadMs)} ms</dd>
        <dt>{t('stats.fps')}</dt>
        <dd>{fps ?? '–'}</dd>
        {buildInfo && (
          <>
            <dt>{t('stats.platform')}</dt>
            <dd>
              {buildInfo.targetOs} / {buildInfo.targetArch}
            </dd>
            <dt>{t('stats.version')}</dt>
            <dd>{buildInfo.version}</dd>
          </>
        )}
      </dl>

      <div className="segmented" role="group" aria-label={t('projection.label')}>
        {(['mercator', 'globe'] as const).map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={projection === option}
            onClick={() => onProjectionChange(option)}
          >
            {t(`projection.${option}`)}
          </button>
        ))}
      </div>

      <h2>{t('determinism.title')}</h2>
      <button type="button" onClick={handleRunCheck} disabled={isRunning}>
        {isRunning ? t('determinism.running') : t('determinism.run', { turns: DETERMINISM_TURNS })}
      </button>
      {report && (
        <>
          <p className="hint">
            {t('determinism.finalHash', { year: report.finalYear, month: report.finalMonth })} (
            {report.elapsedMs} ms)
          </p>
          <div className="hash">{report.finalHash}</div>
        </>
      )}
      {checkError && <p className="hint">{checkError}</p>}
      <p className="hint">{t('determinism.hint')}</p>
    </aside>
  );
}
