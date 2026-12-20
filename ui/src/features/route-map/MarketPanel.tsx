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
  /** First picked airport. */
  origin: AirportId;
  /** Second picked airport. */
  destination: AirportId;
  /** Clears the pick. */
  onClose: () => void;
};

/**
 * Shows the market between two airports and, if a route can be opened, the
 * form to open it.
 */
export function MarketPanel({ overview, origin, destination, onClose }: MarketPanelProps) {
  const { t } = useTranslation('map');
  const locale = useLocale();
  const market = useMarket(origin, destination);
  const openRoute = useUiStore((s) => s.openRoute);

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
        <h2>
          {m.originCode} – {m.destinationCode}
        </h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t('common:close')}
          onClick={onClose}
        >
          ×
        </button>
      </header>
      <p className="hint">
        {m.originCityName ?? '–'} – {m.destinationCityName ?? '–'}
      </p>
      <dl className="stats">
        <dt>{t('market.distance')}</dt>
        <dd>{formatCount(m.distanceKm, locale)} km</dd>
        <dt>{t('market.demandOut')}</dt>
        <dd>{formatCount(m.demandOut, locale)}</dd>
        <dt>{t('market.demandBack')}</dt>
        <dd>{formatCount(m.demandBack, locale)}</dd>
        <dt>{t('market.businessShare')}</dt>
        <dd>{formatPercentBp(m.businessShareBp, locale, 0)}</dd>
        <dt>{t('market.suggestedFare')}</dt>
        <dd>{formatMoney(m.suggestedFareCents, locale)}</dd>
      </dl>
      <p className="hint">{t('market.demandHint')}</p>
      {m.existingRoute !== null ? (
        <button type="button" className="primary" onClick={() => openRoute(m.existingRoute)}>
          {t('market.showRoute')}
        </button>
      ) : m.problem ? (
        <p className="error">{commandErrorMessage(m.problem)}</p>
      ) : (
        <OpenRouteForm
          key={`${origin}-${destination}`}
          overview={overview}
          market={m}
          onOpened={onClose}
        />
      )}
    </div>
  );
}
