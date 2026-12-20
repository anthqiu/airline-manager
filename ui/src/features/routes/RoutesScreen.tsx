import { createColumnHelper } from '@tanstack/react-table';
import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { RouteRow } from '../../bindings/RouteRow';
import { DataTable } from '../../components/DataTable';
import { useRoutes } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { RouteDetailPanel } from './RouteDetailPanel';

const column = createColumnHelper<RouteRow>();

/** The route list with the selected route's detail beside it. */
export function RoutesScreen() {
  const { t } = useTranslation('routes');
  const locale = useLocale();
  const routes = useRoutes();
  const selected = useUiStore((s) => s.selectedRoute);
  const openRoute = useUiStore((s) => s.openRoute);
  const setScreen = useUiStore((s) => s.setScreen);

  const columns = useMemo(
    () => [
      column.accessor((r) => `${r.originCode}–${r.destinationCode}`, {
        id: 'route',
        header: t('columns.route'),
        cell: (info) => (
          <>
            {info.getValue()}
            {info.row.original.isRampingUp && (
              <span className="chip" title={t('rampingUpHint')}>
                {t('rampingUp')}
              </span>
            )}
          </>
        ),
      }),
      column.accessor('distanceKm', {
        header: t('columns.distance'),
        cell: (info) => `${formatCount(info.getValue(), locale)} km`,
        meta: { isNumeric: true },
      }),
      column.accessor('aircraftTypeCode', { header: t('columns.type') }),
      column.accessor('servicePreset', {
        header: t('columns.service'),
        cell: (info) => t(`common:servicePreset.${info.getValue()}`),
      }),
      column.accessor('weeklyRoundTrips', {
        header: t('columns.frequency'),
        cell: (info) => {
          const row = info.row.original;
          return row.scheduledRoundTrips < row.weeklyRoundTrips ? (
            <span className="tone-warning" title={t('underScheduledHint')}>
              {row.scheduledRoundTrips}/{row.weeklyRoundTrips}
            </span>
          ) : (
            row.weeklyRoundTrips
          );
        },
        meta: { isNumeric: true },
      }),
      column.accessor('baseFareCents', {
        header: t('columns.fare'),
        cell: (info) => formatMoney(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => r.lastMonth?.outlook.passengers ?? -1, {
        id: 'passengers',
        header: t('columns.passengers'),
        cell: (info) => (info.getValue() < 0 ? '–' : formatCount(info.getValue(), locale)),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => r.lastMonth?.outlook.loadFactorBp ?? -1, {
        id: 'loadFactor',
        header: t('columns.loadFactor'),
        cell: (info) => (info.getValue() < 0 ? '–' : formatPercentBp(info.getValue(), locale)),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => r.lastMonth?.outlook.profitCents ?? Number.NEGATIVE_INFINITY, {
        id: 'profit',
        header: t('columns.profit'),
        cell: (info) => {
          const value = info.getValue();
          if (!Number.isFinite(value)) {
            return '–';
          }
          return (
            <span className={value < 0 ? 'tone-negative' : undefined}>
              {formatMoney(value, locale, true)}
            </span>
          );
        },
        meta: { isNumeric: true },
      }),
    ],
    [t, locale],
  );

  if (routes.isError) {
    return <div className="status">{errorMessage(routes.error)}</div>;
  }
  if (!routes.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  return (
    <div className="split-screen">
      <section className="split-main">
        <header className="screen-header">
          <h1>{t('title')}</h1>
          <button type="button" onClick={() => setScreen('map')}>
            {t('openOnMap')}
          </button>
        </header>
        <DataTable
          label={t('title')}
          columns={columns}
          data={routes.data}
          getRowId={(r) => String(r.id)}
          selectedRowId={selected === null ? null : String(selected)}
          onRowClick={(r) => openRoute(r.id)}
          emptyText={t('empty')}
        />
        <p className="hint">{t('lastMonthHint')}</p>
      </section>
      {selected !== null && routes.data.some((r) => r.id === selected) && (
        <aside className="split-side">
          <RouteDetailPanel key={selected} route={selected} onClose={() => openRoute(null)} />
        </aside>
      )}
    </div>
  );
}
