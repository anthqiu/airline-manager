import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { useMarket } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { commandErrorMessage, errorMessage } from '../../services/errorMessage';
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
    return <p className="error">{errorMessage(market.error)}</p>;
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
        <table className="data-table compact">
          <thead>
            <tr>
              <th>{t('market.market')}</th>
              <th className="numeric">{t('market.demandOut')}</th>
              <th className="numeric">{t('market.demandBack')}</th>
              <th className="numeric">{t('market.businessShare')}</th>
              <th className="numeric">{t('market.suggestedFare')}</th>
            </tr>
          </thead>
          <tbody>
            {m.markets.map((pm) => (
              <tr key={`${pm.fromStop}-${pm.toStop}`}>
                <td>
                  {pm.fromCode}–{pm.toCode}
                </td>
                <td className="numeric">{formatCount(pm.demandOut, locale)}</td>
                <td className="numeric">{formatCount(pm.demandBack, locale)}</td>
                <td className="numeric">{formatPercentBp(pm.businessShareBp, locale, 0)}</td>
                <td className="numeric">{formatMoney(pm.suggestedFareCents, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <p className="hint">{t('market.demandHint')}</p>
      {m.existingRoute !== null ? (
        <button type="button" className="primary" onClick={() => openRoute(m.existingRoute)}>
          {t('market.showRoute')}
        </button>
      ) : m.problem ? (
        <p className="error">{commandErrorMessage(m.problem)}</p>
      ) : (
        <OpenRouteForm key={m.stops.join('-')} overview={overview} market={m} onOpened={onClose} />
      )}
    </div>
  );
}
