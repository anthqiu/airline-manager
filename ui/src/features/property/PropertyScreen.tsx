import { createColumnHelper } from '@tanstack/react-table';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AwarenessView } from '../../bindings/AwarenessView';
import type { BuildOption } from '../../bindings/BuildOption';
import type { Command } from '../../bindings/Command';
import type { PropertyView } from '../../bindings/PropertyView';
import type { StadiumView } from '../../bindings/StadiumView';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DataTable } from '../../components/DataTable';
import { StatCard } from '../../components/StatCard';
import { useCompetitors, usePropertyOverview, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';

const ownedColumn = createColumnHelper<PropertyView>();
const optionColumn = createColumnHelper<BuildOption>();
const stadiumColumn = createColumnHelper<StadiumView>();
const awarenessColumn = createColumnHelper<AwarenessView>();

/**
 * The property screen: lounges, hotels and parking/retail concessions at
 * the airports the player flies from, stadium naming rights in the cities
 * it serves, and its brand awareness city by city.
 */
export function PropertyScreen() {
  const { t } = useTranslation('property');
  const locale = useLocale();
  const overview = usePropertyOverview();
  const competitors = useCompetitors();
  const submit = useSubmitCommand();
  const player = competitors.data?.find((c) => c.isSelf)?.airline;
  const [picked, setPicked] = useState<number | null>(null);

  const { mutate } = submit;
  const isBusy = submit.isPending;
  const airports = overview.data?.airports;
  const airport = airports?.find((a) => a.airport === picked) ?? airports?.[0];

  const ownedColumns = useMemo(() => {
    const send = (command: Command) => mutate(command);
    return [
      ownedColumn.accessor((r) => `${r.iataCode} · ${t(`kindName.${r.property.kind}`)}`, {
        id: 'property',
        header: t('columns.property'),
      }),
      ownedColumn.accessor('turnsToOpen', {
        header: t('columns.status'),
        cell: (info) =>
          info.getValue() === 0 ? t('open') : t('opensIn', { count: info.getValue() }),
      }),
      ownedColumn.accessor((r) => r.lastMonth?.customers ?? 0, {
        id: 'customers',
        header: t('columns.customers'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      ownedColumn.accessor((r) => r.lastMonth?.revenueCents ?? 0, {
        id: 'revenue',
        header: t('columns.revenue'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      ownedColumn.accessor(
        (r) => (r.lastMonth ? r.lastMonth.costsCents + r.lastMonth.depreciationCents : 0),
        {
          id: 'costs',
          header: t('columns.costs'),
          cell: (info) => formatMoney(info.getValue(), locale, true),
          meta: { isNumeric: true },
        },
      ),
      ownedColumn.accessor((r) => r.property.book_value_cents, {
        id: 'book',
        header: t('columns.bookValue'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      ownedColumn.display({
        id: 'actions',
        header: '',
        cell: (info) => {
          const row = info.row.original;
          return (
            <button
              type="button"
              disabled={isBusy || player === undefined}
              title={t('sellHint')}
              onClick={() =>
                player !== undefined &&
                send({
                  type: 'sell_property',
                  airline: player,
                  airport: row.property.airport,
                  property: row.property.kind,
                })
              }
            >
              {t('sell', { amount: formatMoney(row.saleProceedsCents, locale, true) })}
            </button>
          );
        },
      }),
    ];
  }, [t, locale, mutate, isBusy, player]);

  const optionColumns = useMemo(() => {
    const at = airport?.airport;
    return [
      optionColumn.accessor('kind', {
        header: t('columns.property'),
        cell: (info) => (
          <>
            <div>{t(`kindName.${info.getValue()}`)}</div>
            <div className="hint">{t(`effect.${info.getValue()}`)}</div>
          </>
        ),
      }),
      optionColumn.accessor('costCents', {
        header: t('columns.price'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      optionColumn.accessor('buildTurns', {
        header: t('columns.buildTime'),
        cell: (info) => t('months', { count: info.getValue() }),
        meta: { isNumeric: true },
      }),
      optionColumn.accessor('revenueCents', {
        header: t('columns.estimatedRevenue'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      optionColumn.accessor((r) => r.costsCents + r.depreciationCents, {
        id: 'costs',
        header: t('columns.estimatedCosts'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      optionColumn.display({
        id: 'actions',
        header: '',
        cell: (info) => {
          const row = info.row.original;
          if (row.isOwned) {
            return <span className="chip">{t('alreadyOwned')}</span>;
          }
          return (
            <button
              type="button"
              disabled={isBusy || player === undefined || at === undefined}
              onClick={() =>
                player !== undefined &&
                at !== undefined &&
                mutate({ type: 'build_property', airline: player, airport: at, property: row.kind })
              }
            >
              {t('build')}
            </button>
          );
        },
      }),
    ];
  }, [t, locale, mutate, isBusy, player, airport?.airport]);

  const stadiumColumns = useMemo(
    () => [
      stadiumColumn.accessor('name', { header: t('columns.city') }),
      stadiumColumn.accessor('populationThousands', {
        header: t('columns.population'),
        cell: (info) => formatCount(info.getValue() * 1000, locale),
        meta: { isNumeric: true },
      }),
      stadiumColumn.accessor((r) => r.contract?.fee_cents_per_month ?? r.feeCents, {
        id: 'fee',
        header: t('columns.fee'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      stadiumColumn.accessor('awarenessBp', {
        header: t('columns.awareness'),
        cell: (info) => formatPercentBp(info.getValue(), locale, 0),
        meta: { isNumeric: true },
      }),
      stadiumColumn.display({
        id: 'holder',
        header: t('columns.holder'),
        cell: (info) => {
          const row = info.row.original;
          const city = row.city;
          if (row.contract) {
            return (
              <>
                <span>{t('yoursFor', { count: row.monthsLeft })}</span>{' '}
                <button
                  type="button"
                  disabled={isBusy || player === undefined}
                  onClick={() =>
                    player !== undefined &&
                    mutate({ type: 'end_naming_rights', airline: player, city })
                  }
                >
                  {t('endNaming', { amount: formatMoney(row.cancelCents, locale, true) })}
                </button>
              </>
            );
          }
          if (row.holderName !== null) {
            return row.holderName;
          }
          return (
            <button
              type="button"
              disabled={isBusy || player === undefined}
              onClick={() =>
                player !== undefined && mutate({ type: 'buy_naming_rights', airline: player, city })
              }
            >
              {t('buyNaming')}
            </button>
          );
        },
      }),
    ],
    [t, locale, mutate, isBusy, player],
  );

  const awarenessColumns = useMemo(
    () => [
      awarenessColumn.accessor('name', { header: t('columns.city') }),
      awarenessColumn.accessor('levelBp', {
        header: t('columns.awareness'),
        cell: (info) => formatPercentBp(info.getValue(), locale, 0),
        meta: { isNumeric: true },
      }),
      awarenessColumn.accessor('targetBp', {
        header: t('columns.target'),
        cell: (info) => formatPercentBp(info.getValue(), locale, 0),
        meta: { isNumeric: true },
      }),
    ],
    [t, locale],
  );

  if (overview.isError) {
    return <div className="status">{errorMessage(overview.error)}</div>;
  }
  if (!overview.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const data = overview.data;
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="property" />
        </h1>
      </header>
      <p className="hint">{t('intro')}</p>
      <div className="stat-grid">
        <StatCard
          label={t('revenueLastMonth')}
          value={formatMoney(data.revenueLastMonthCents, locale, true)}
        />
        <StatCard
          label={t('costsLastMonth')}
          value={formatMoney(data.costsLastMonthCents, locale, true)}
        />
      </div>
      {submit.isError && <ErrorNote error={submit.error} />}

      <h2>{t('owned.title')}</h2>
      <DataTable
        label={t('owned.title')}
        columns={ownedColumns}
        data={data.properties}
        getRowId={(r) => `${r.property.airport}-${r.property.kind}`}
        emptyText={t('owned.empty')}
      />

      <h2>{t('buildTitle')}</h2>
      {airport ? (
        <>
          <label>
            {t('airportLabel')}{' '}
            <select value={airport.airport} onChange={(e) => setPicked(Number(e.target.value))}>
              {data.airports.map((a) => (
                <option key={a.airport} value={a.airport}>
                  {t('airportOption', {
                    code: a.iataCode,
                    name: a.name,
                    passengers: formatCount(a.passengers, locale),
                  })}
                </option>
              ))}
            </select>
          </label>
          <p className="hint">
            {t('airportTraffic', {
              passengers: formatCount(airport.passengers, locale),
              premium: formatCount(airport.premiumPassengers, locale),
            })}
          </p>
          <DataTable
            label={t('buildTitle')}
            columns={optionColumns}
            data={airport.options}
            getRowId={(r) => r.kind}
            emptyText={t('noAirports')}
          />
        </>
      ) : (
        <p className="hint">{t('noAirports')}</p>
      )}

      <h2>{t('stadiums.title')}</h2>
      <p className="hint">
        {t('stadiums.hint', {
          count: data.namingTermTurns,
          share: formatPercentBp(data.namingCancelBp, locale, 0),
        })}
      </p>
      <DataTable
        label={t('stadiums.title')}
        columns={stadiumColumns}
        data={data.stadiums}
        getRowId={(r) => String(r.city)}
        emptyText={t('stadiums.empty')}
      />

      <h2>
        {t('awareness.title')} <HelpButton topic="demand" />
      </h2>
      <p className="hint">{t('awareness.hint')}</p>
      <DataTable
        label={t('awareness.title')}
        columns={awarenessColumns}
        data={data.awareness}
        getRowId={(r) => String(r.city)}
        emptyText={t('awareness.empty')}
      />
    </section>
  );
}
