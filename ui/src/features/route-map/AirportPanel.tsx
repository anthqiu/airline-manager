import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { RouteId } from '../../bindings/RouteId';
import { useAirportDetail } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { SeasonChart } from '../economy/SeasonChart';
import { IntelLocked } from '../intel/IntelLocked';

/** Props of {@link AirportPanel}. */
export type AirportPanelProps = {
  /** The airport to show. */
  airport: AirportId;
  /** Called when one of the player's routes in the list is clicked. */
  onRouteClick: (route: RouteId) => void;
  /** Called to start planning a route from this airport. */
  onPlanFrom: (airport: AirportId) => void;
  /** Called to close the panel. */
  onClose: () => void;
  /** Shown first, above the airport's own figures. */
  children?: ReactNode;
};

/**
 * The map's info-mode side panel for one airport: the airport, its city and
 * demand, flights and slots, the player's routes there and, with the market
 * intelligence VP, every airline flying from it. One figure per line.
 */
export function AirportPanel({
  airport,
  onRouteClick,
  onPlanFrom,
  onClose,
  children,
}: AirportPanelProps) {
  const { t } = useTranslation('intel');
  const locale = useLocale();
  const detail = useAirportDetail(airport);

  if (detail.isError) {
    return <div className="status">{errorMessage(detail.error)}</div>;
  }
  if (!detail.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const d = detail.data;
  const a = d.airport;
  const number = (value: number, digits = 2) =>
    value.toLocaleString(locale, { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return (
    <div className="airport-panel">
      <header className="panel-header">
        <h2>
          {a.iataCode} · {a.name}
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
        {[a.municipality, a.isoCountry].filter(Boolean).join(', ')}
        {d.isHomeBase && <span className="chip">{t('airport.homeBase')}</span>}
        {!d.isHomeBase && d.isHub && <span className="chip">{t('airport.hub')}</span>}
      </p>
      {a.city !== null && (
        <button type="button" onClick={() => onPlanFrom(airport)}>
          {t('airport.planHere')}
        </button>
      )}

      {children}

      <h3>{t('airport.basics')}</h3>
      <dl className="stats">
        <dt>{t('airport.icao')}</dt>
        <dd>{d.icaoCode || '–'}</dd>
        <dt>{t('airport.rank')}</dt>
        <dd>#{formatCount(a.trafficRank, locale)}</dd>
        <dt>{t('airport.tier')}</dt>
        <dd>
          {t(
            `map:legend.${a.tier === 'world_top' ? 'worldTop' : a.tier === 'world_major' ? 'worldMajor' : 'other'}`,
          )}
        </dd>
        <dt>{t('airport.size')}</dt>
        <dd>{t(`airport.sizes.${a.size}`)}</dd>
        <dt>{t('airport.elevation')}</dt>
        <dd>
          {d.elevationFt === null
            ? '–'
            : t('airport.feet', { value: formatCount(d.elevationFt, locale) })}
        </dd>
        <dt>{t('airport.runway')}</dt>
        <dd>
          {d.longestRunwayFt === null
            ? '–'
            : t('airport.feet', { value: formatCount(d.longestRunwayFt, locale) })}
        </dd>
        <dt>{t('airport.longRunways')}</dt>
        <dd>{d.longRunwayCount}</dd>
      </dl>

      <h3>{t('airport.city')}</h3>
      {d.city === null ? (
        <p className="hint">{t('airport.noCity')}</p>
      ) : (
        <dl className="stats">
          <dt>{t('airport.city')}</dt>
          <dd>{d.city.name}</dd>
          <dt>{t('airport.population')}</dt>
          <dd>{formatCount(d.city.populationThousands * 1000, locale)}</dd>
          <dt>{t('airport.income')}</dt>
          <dd>{number(d.city.incomeIndex)}</dd>
          <dt>{t('airport.business')}</dt>
          <dd>{number(d.city.businessIndex)}</dd>
          <dt>{t('airport.tourism')}</dt>
          <dd>{number(d.city.tourismIndex)}</dd>
          <dt>{t('airport.cityAirports')}</dt>
          <dd>{d.city.airportCodes.join(', ')}</dd>
          <dt>{t('airport.regionEconomy')}</dt>
          <dd>
            {t(`economy:region.${d.city.region}`)} · {number(d.city.regionEconomyIndex)}
          </dd>
          <dt>{t('airport.season')}</dt>
          <dd>{t(`economy:curve.${d.city.seasonCurve}`)}</dd>
        </dl>
      )}
      {d.city !== null && (
        <SeasonChart
          curves={[
            { name: t('economy:curve.business'), factors: d.city.businessSeason },
            {
              name: t('economy:leisureCurve', { curve: t(`economy:curve.${d.city.seasonCurve}`) }),
              factors: d.city.leisureSeason,
            },
          ]}
          label={t('airport.seasonChart')}
          height={160}
        />
      )}

      <h3>{t('airport.demand')}</h3>
      <dl className="stats">
        <dt title={t('airport.demandIndexHint')}>{t('airport.demandIndex')}</dt>
        <dd>{number(d.trafficScore, 1)}</dd>
        {d.city !== null && (
          <>
            <dt>{t('airport.cityDemand')}</dt>
            <dd>{formatCount(d.cityMonthlyDemand, locale)}</dd>
          </>
        )}
      </dl>
      {d.topMarkets.length > 0 && (
        <>
          <h4>{t('airport.topMarkets')}</h4>
          <ul className="plain-list">
            {d.topMarkets.map((m) => (
              <li key={m.city}>
                <div>{t('airport.marketLine', { code: m.airportCode, city: m.cityName })}</div>
                <div className="hint indent">
                  {t('airport.marketDemand', {
                    demand: formatCount(m.monthlyDemand, locale),
                    distance: formatCount(m.distanceKm, locale),
                  })}
                </div>
              </li>
            ))}
          </ul>
        </>
      )}

      <h3>{t('airport.flights')}</h3>
      <dl className="stats">
        <dt>{t('airport.ownMovements')}</dt>
        <dd>{formatCount(d.ownWeeklyMovements, locale)}</dd>
        <dt>{t('airport.allMovements')}</dt>
        <dd>{formatCount(d.allWeeklyMovements, locale)}</dd>
        <dt>{t('airport.airlineCount')}</dt>
        <dd>{d.airlineCount}</dd>
      </dl>
      <h4>{t('airport.slots')}</h4>
      {d.slots === null ? (
        <p className="hint">{t('airport.notCoordinated')}</p>
      ) : (
        <dl className="stats">
          <dt>{t('airport.slotCapacity')}</dt>
          <dd>{formatCount(d.slots.capacity, locale)}</dd>
          <dt>{t('airport.slotHeld')}</dt>
          <dd>{formatCount(d.slots.held, locale)}</dd>
          <dt>{t('airport.slotPool')}</dt>
          <dd>{formatCount(d.slots.pool, locale)}</dd>
          <dt>{t('airport.slotOwn')}</dt>
          <dd>{formatCount(d.slots.ownHeld, locale)}</dd>
        </dl>
      )}

      <h3>{t('airport.ownRoutes')}</h3>
      {d.ownRoutes.length === 0 ? (
        <p className="hint">{t('airport.noOwnRoutes')}</p>
      ) : (
        <ul className="plain-list">
          {d.ownRoutes.map((r) => (
            <li key={r.route}>
              <button type="button" className="link-button" onClick={() => onRouteClick(r.route)}>
                {r.stopCodes.join('–')}
              </button>
              <div className="hint indent">
                {t('airport.routeLine', { trips: r.weeklyRoundTrips })}
                {r.loadFactorBp !== null && ` · ${formatPercentBp(r.loadFactorBp, locale)}`}
                {r.profitCents !== null && (
                  <span className={r.profitCents < 0 ? 'tone-negative' : undefined}>
                    {` · ${formatMoney(r.profitCents, locale, true)}`}
                  </span>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}

      <h3>{t('airport.airlines')}</h3>
      {d.airlines === null ? (
        <IntelLocked role={d.intelRole} />
      ) : (
        <ul className="plain-list">
          {d.airlines.map((x) => (
            <li key={x.airline}>
              <div>
                {x.name}
                {x.isSelf && <span className="chip">{t('competitors:you')}</span>}
                {x.isHub && <span className="chip">{t('airport.isHub')}</span>}
              </div>
              <div className="hint indent">
                {t('airport.airlineLine', {
                  movements: formatCount(x.weeklyMovements, locale),
                  routes: x.routes,
                })}
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
