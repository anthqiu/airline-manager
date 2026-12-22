import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DemandOutlookChart } from '../../components/DemandOutlookChart';
import { useMarket } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { asCommandError } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { OpenRouteForm } from './OpenRouteForm';

/** Props of {@link MarketPanel}. */
export type MarketPanelProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** The picked airports in order: the stops of the planned route. */
  stops: AirportId[];
  /** Clears the pick. */
  onClose: () => void;
};

/**
 * Plans a route through the picked airports: its legs, every market it
 * serves (each pair of stops) and, if the route can be opened, the form to
 * open it. The route is flown out through the stops and back the same way.
 */
export function MarketPanel({ overview, stops, onClose }: MarketPanelProps) {
  const { t } = useTranslation('map');
  const locale = useLocale();
  const market = useMarket(stops);
  const openRoute = useUiStore((s) => s.openRoute);
  const removePick = useUiStore((s) => s.removePick);

  if (market.isError) {
    return <ErrorNote error={market.error} />;
  }
  if (!market.data) {
    return <p className="hint">{t('common:loading')}</p>;
  }
  const m = market.data;
  return (
    <div className="market-panel">
      <header className="dialog-header">
        <h2>{m.stopCodes.join(' – ')}</h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t('common:close')}
          onClick={onClose}
        >
          ×
        </button>
      </header>
      <ol className="stop-list">
        {m.stopCodes.map((code, i) => (
          <li key={`${code}-${i}`}>
            <strong>{code}</strong> <span className="hint">{m.cityNames[i] ?? '–'}</span>
            {i > 0 && <span className="hint"> · {formatCount(m.legKm[i - 1], locale)} km</span>}
            <button
              type="button"
              className="icon-button"
              aria-label={t('plan.removeStop', { code })}
              onClick={() => removePick(i)}
            >
              ×
            </button>
          </li>
        ))}
      </ol>
      <p className="hint">
        {m.stops.length < m.maxStops
          ? t('plan.addStop', { max: m.maxStops })
          : t('plan.fullStops', { max: m.maxStops })}
      </p>
      <dl className="stats">
        <dt>{t('market.distance')}</dt>
        <dd>{formatCount(m.distanceKm, locale)} km</dd>
      </dl>
      {m.markets.length > 0 && (
        <div className="market-list">
          {m.markets.map((pm) => (
            <section key={`${pm.fromStop}-${pm.toStop}`} className="market-block">
              <div className="market-name">
                <strong>
                  {pm.fromCode}–{pm.toCode}
                </strong>
                <span className="hint">{formatCount(pm.distanceKm, locale)} km</span>
              </div>
              <dl className="stats market-stats">
                <dt>{t('market.demandOut')}</dt>
                <dd>{formatCount(pm.demandOut, locale)}</dd>
                <dt>{t('market.demandBack')}</dt>
                <dd>{formatCount(pm.demandBack, locale)}</dd>
                <dt>{t('market.businessShare')}</dt>
                <dd>{formatPercentBp(pm.businessShareBp, locale, 0)}</dd>
                <dt>{t('market.suggestedFare')}</dt>
                <dd>{formatMoney(pm.suggestedFareCents, locale)}</dd>
              </dl>
            </section>
          ))}
        </div>
      )}
      <p className="hint">
        {t('market.demandHint')} <HelpButton topic="demand" />
      </p>
      {m.demandOutlook.length > 0 && (
        <>
          <h3>
            {t('common:demandOutlook.title')} <HelpButton topic="seasons" />
          </h3>
          <DemandOutlookChart outlook={m.demandOutlook} />
        </>
      )}
      {m.existingRoute !== null ? (
        <button type="button" className="primary" onClick={() => openRoute(m.existingRoute)}>
          {t('market.showRoute')}
        </button>
      ) : m.problem ? (
        <ErrorNote error={asCommandError(m.problem)} />
      ) : (
        <OpenRouteForm key={m.stops.join('-')} overview={overview} market={m} onOpened={onClose} />
      )}
    </div>
  );
}
