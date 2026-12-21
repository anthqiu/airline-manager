import { createColumnHelper } from '@tanstack/react-table';
import { Fragment, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompetingRoute } from '../../bindings/CompetingRoute';
import type { RouteId } from '../../bindings/RouteId';
import { DataTable } from '../../components/DataTable';
import { Dialog } from '../../components/Dialog';
import { useRouteInfo } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { type FareView, useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { IntelLocked } from '../intel/IntelLocked';
import { formatClassFares, formatFareLevels } from '../intel/formatFareLevels';

/** Props of {@link RouteInfoDialog}. */
export type RouteInfoDialogProps = {
  /** The route, the player's or another airline's. */
  route: RouteId;
  /** Called to open the player's route on the routes screen. */
  onOpenDetail: (route: RouteId) => void;
  /** Called to close the popup. */
  onClose: () => void;
};

const column = createColumnHelper<CompetingRoute>();

/** Formats a money amount that may be missing. */
function money(cents: number | null, locale: string): string {
  return cents === null ? '–' : formatMoney(cents, locale, true);
}

/**
 * The map's info-mode popup for a route: its results, the markets it
 * serves and, with the market intelligence VP, every competing route with
 * its frequency, aircraft, fares and results.
 */
export function RouteInfoDialog({ route, onOpenDetail, onClose }: RouteInfoDialogProps) {
  const { t } = useTranslation('intel');
  const locale = useLocale();
  const info = useRouteInfo(route);
  const fareView = useUiStore((s) => s.fareView);
  const setFareView = useUiStore((s) => s.setFareView);

  const columns = useMemo(
    () => [
      column.accessor('airlineName', {
        header: t('route.columns.airline'),
        cell: (c) => (
          <>
            {c.getValue()}
            {c.row.original.isSelf && <span className="chip">{t('competitors:you')}</span>}
          </>
        ),
      }),
      column.accessor((r) => r.stopCodes.join('–'), {
        id: 'route',
        header: t('route.columns.route'),
      }),
      column.accessor((r) => r.sharedMarkets.join(', '), {
        id: 'shared',
        header: t('route.columns.shared'),
      }),
      column.accessor('weeklyRoundTrips', {
        header: t('route.columns.weekly'),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => r.aircraftTypes.join(', '), {
        id: 'aircraft',
        header: t('route.columns.aircraft'),
      }),
      column.accessor(
        (r) =>
          fareView === 'fare'
            ? formatClassFares(r.faresCents, locale)
            : formatFareLevels(
                r.fareLevelsBp,
                locale,
                r.faresCents.map((f) => f !== null),
              ),
        {
          // A new id per view: the table caches cell values by column id.
          id: `fares-${fareView}`,
          header: fareView === 'fare' ? t('route.columns.fares') : t('route.columns.fareLevels'),
          meta: { isNumeric: true },
        },
      ),
      column.accessor((r) => r.passengers ?? -1, {
        id: 'passengers',
        header: t('route.columns.passengers'),
        cell: (c) => (c.getValue() < 0 ? '–' : formatCount(c.getValue(), locale)),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => r.loadFactorBp ?? -1, {
        id: 'loadFactor',
        header: t('route.columns.loadFactor'),
        cell: (c) => (c.getValue() < 0 ? '–' : formatPercentBp(c.getValue(), locale)),
        meta: { isNumeric: true },
      }),
      column.accessor('revenueCents', {
        header: t('route.columns.revenue'),
        cell: (c) => money(c.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor('profitCents', {
        header: t('route.columns.profit'),
        cell: (c) => {
          const v = c.getValue();
          return (
            <span className={v !== null && v < 0 ? 'tone-negative' : undefined}>
              {money(v, locale)}
            </span>
          );
        },
        meta: { isNumeric: true },
      }),
    ],
    [t, locale, fareView],
  );

  const d = info.data;
  const title = d
    ? t('route.title', { route: d.stopCodes.join('–'), airline: d.airlineName })
    : t('route.summary');
  const lastMonth = d?.row?.lastMonth ?? null;
  // Fares of the route's first market stand for the route in the summary.
  const firstMarket = d?.markets[0] ?? null;
  const summaryFares = firstMarket?.faresCents ?? null;
  return (
    <Dialog
      title={title}
      onClose={onClose}
      isWide
      headerActions={
        <div className="segmented" role="group" aria-label={t('route.fareView.label')}>
          {(['level', 'fare'] as FareView[]).map((option) => (
            <button
              key={option}
              type="button"
              aria-pressed={fareView === option}
              onClick={() => setFareView(option)}
            >
              {t(`route.fareView.${option}`)}
            </button>
          ))}
        </div>
      }
      footer={
        d?.isOwn ? (
          <button type="button" className="primary" onClick={() => onOpenDetail(d.route)}>
            {t('route.openDetail')}
          </button>
        ) : undefined
      }
    >
      {info.isError && <p className="error">{errorMessage(info.error)}</p>}
      {!d && !info.isError && <p className="status">{t('common:loading')}</p>}
      {d && (
        <div className="route-info">
          <section>
            <h3>{t('route.summary')}</h3>
            <dl className="stats">
              <dt>{t('route.airline')}</dt>
              <dd>{d.airlineName}</dd>
              <dt>{t('route.distance')}</dt>
              <dd>{formatCount(d.distanceKm, locale)} km</dd>
              <dt>{t('route.class')}</dt>
              <dd>{t(`common:routeClass.${d.routeClass}`)}</dd>
              {d.row && (
                <>
                  <dt>{t('route.weekly')}</dt>
                  <dd>{d.row.weeklyRoundTrips}</dd>
                  {fareView === 'fare' && summaryFares && firstMarket ? (
                    <>
                      <dt>
                        {t('route.fares', {
                          market: `${firstMarket.fromCode}–${firstMarket.toCode}`,
                        })}
                      </dt>
                      <dd>{formatClassFares(summaryFares, locale)}</dd>
                    </>
                  ) : (
                    <>
                      <dt>{t('route.fareLevels')}</dt>
                      <dd>
                        {formatFareLevels(
                          d.row.fareLevelsBp,
                          locale,
                          summaryFares?.map((f) => f !== null),
                        )}
                      </dd>
                    </>
                  )}
                </>
              )}
            </dl>
            {d.row &&
              (lastMonth ? (
                <>
                  <h4>{t('route.lastMonth')}</h4>
                  <dl className="stats">
                    <dt>{t('route.passengers')}</dt>
                    <dd>{formatCount(lastMonth.outlook.passengers, locale)}</dd>
                    <dt>{t('route.loadFactor')}</dt>
                    <dd>{formatPercentBp(lastMonth.outlook.loadFactorBp, locale)}</dd>
                    <dt>{t('route.revenue')}</dt>
                    <dd>{formatMoney(lastMonth.outlook.revenueCents, locale, true)}</dd>
                    <dt>{t('route.profit')}</dt>
                    <dd className={lastMonth.outlook.profitCents < 0 ? 'tone-negative' : undefined}>
                      {formatMoney(lastMonth.outlook.profitCents, locale, true)}
                    </dd>
                    <dt>{t('route.onTime')}</dt>
                    <dd>{formatPercentBp(lastMonth.onTimeBp, locale)}</dd>
                  </dl>
                </>
              ) : (
                <p className="hint">{t('route.notFlown')}</p>
              ))}
          </section>
          <section>
            <h3>{t('route.markets')}</h3>
            {d.markets.map((m) => (
              <dl key={`${m.fromCode}-${m.toCode}`} className="stats market-block">
                <dt className="market-group">
                  {m.fromCode}–{m.toCode}
                </dt>
                <dd>{formatCount(m.distanceKm, locale)} km</dd>
                {m.faresCents !== null && (
                  <>
                    <dt>{t('route.classFares')}</dt>
                    <dd>{formatClassFares(m.faresCents, locale)}</dd>
                  </>
                )}
                <dt>{t('route.demand')}</dt>
                <dd>{m.lastMonthDemand === null ? '–' : formatCount(m.lastMonthDemand, locale)}</dd>
                {m.carriers.length > 0 && (
                  <>
                    <dt>{t('route.carriers')}</dt>
                    <dd />
                    {m.carriers.map((c) => (
                      <Fragment key={c.airline}>
                        <dt className="market-sub">{c.name}</dt>
                        <dd>
                          {formatPercentBp(c.shareBp, locale)} · {formatCount(c.passengers, locale)}
                        </dd>
                      </Fragment>
                    ))}
                  </>
                )}
              </dl>
            ))}
          </section>
          <section className="route-info-wide">
            <h3>{t('route.competing')}</h3>
            {d.competing === null ? (
              <IntelLocked role={d.intelRole} />
            ) : (
              <DataTable
                label={t('route.competing')}
                columns={columns}
                data={d.competing}
                getRowId={(r) => String(r.route)}
                emptyText={t('route.noCompeting')}
              />
            )}
          </section>
        </div>
      )}
    </Dialog>
  );
}
