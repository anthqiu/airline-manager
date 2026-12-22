import { Fragment, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Command } from '../../bindings/Command';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
import type { RouteDetail } from '../../bindings/RouteDetail';
import type { RouteId } from '../../bindings/RouteId';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DemandOutlookChart } from '../../components/DemandOutlookChart';
import { EChart } from '../../components/EChart';
import { TicketSalesTable } from '../../components/TicketSalesTable';
import type { DiscountMode } from '../../bindings/DiscountMode';
import { type DiscountChange, DiscountEditor } from './DiscountEditor';
import { EstimateTable } from '../../components/EstimateTable';
import { FareLevelsEditor } from '../../components/FareLevelsEditor';
import { timeSeriesOption } from '../../components/chartOptions';
import { useEstimate, useRouteDetail, useSubmitCommand } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { CABIN_CODES, formatSeats } from '../fleet/configLabel';
import { ServicePresetSelect } from '../service/ServicePresetSelect';
import { AssignmentEditor } from './AssignmentEditor';
import { FareGroupTable } from './FareGroupTable';

/** Slider step of the overbooking rate. Unit: basis points. */
const OVERBOOKING_STEP_BP = 50;
/** Premium cabins in the order the market list shows their fares, cheapest first (indices in the core's class order). */
const PREMIUM_DISPLAY_ORDER = [2, 1, 0] as const;
/** Props of {@link RouteDetailPanel}. */
export type RouteDetailPanelProps = {
  /** The route to show. */
  route: RouteId;
  /** Closes the panel. */
  onClose: () => void;
};

/**
 * One route's settings and history. Changing a setting shows the core's
 * estimate of the effect; "Apply" queues the change for this turn.
 */
export function RouteDetailPanel({ route, onClose }: RouteDetailPanelProps) {
  const { t } = useTranslation('routes');
  const detail = useRouteDetail(route);
  if (detail.isError) {
    return <ErrorNote error={detail.error} />;
  }
  if (!detail.data) {
    return <p className="hint">{t('common:loading')}</p>;
  }
  return <RouteEditor detail={detail.data} onClose={onClose} />;
}

/** The editor once the detail has loaded. */
function RouteEditor({ detail, onClose }: { detail: RouteDetail; onClose: () => void }) {
  const { t } = useTranslation('routes');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const [draft, setDraft] = useState<Command | null>(null);
  const [isClosing, setIsClosing] = useState(false);
  const route = detail.row.id;
  const estimate = useEstimate(useDebouncedValue(draft), route);

  const fareLevels =
    draft?.type === 'set_fare_levels' ? draft.fare_levels_bp : detail.row.fareLevelsBp;
  const assignments: RouteAssignment[] =
    draft?.type === 'set_route_fleet'
      ? draft.assignments
      : detail.row.assignments.map((a) => ({
          config: a.config.config,
          weeklyRoundTrips: a.weeklyRoundTrips,
          ...(a.seasonal ? { seasonal: a.seasonal } : {}),
          ...(a.fareFactorBp !== null ? { fareFactorBp: a.fareFactorBp } : {}),
        }));
  const underScheduled = detail.row.assignments.filter(
    (a) => a.scheduledRoundTrips < a.weeklyRoundTrips,
  );
  const discountMode: DiscountMode =
    draft?.type === 'set_discount_mode'
      ? draft.mode
      : draft?.type === 'set_protection'
        ? { kind: 'manual' }
        : detail.discountMode;
  const protection = draft?.type === 'set_protection' ? draft.protection_bp : detail.protectionBp;
  const handleDiscount = (change: DiscountChange) =>
    setDraft(
      change.kind === 'manual'
        ? { type: 'set_protection', route, protection_bp: 10000 - change.discountShareBp }
        : { type: 'set_discount_mode', route, mode: change.mode },
    );
  const overbooking =
    draft?.type === 'set_overbooking' ? draft.overbooking_bp : detail.overbookingBp;
  const servicePreset =
    draft?.type === 'set_route_service' ? draft.preset : detail.row.servicePreset;

  const handleApply = () => {
    if (draft) {
      submit.mutate(draft, { onSuccess: () => setDraft(null) });
    }
  };
  const handleClose = () => {
    submit.mutate({ type: 'close_route', route }, { onSuccess: onClose });
  };

  const chartOption = useMemo(
    () =>
      timeSeriesOption(
        detail.history.map((m) => t('common:shortDate', m.date)),
        [
          { name: t('chart.revenue'), values: detail.history.map((m) => m.outlook.revenueCents) },
          {
            name: t('chart.profit'),
            values: detail.history.map((m) => m.outlook.profitCents),
            kind: 'bar',
          },
        ],
        (cents) => formatMoney(cents, locale, true),
      ),
    [detail.history, t, locale],
  );
  const last = detail.row.lastMonth;

  return (
    <div className="route-detail">
      <header className="dialog-header">
        <h2>{detail.row.stopCodes.join(' – ')}</h2>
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
        {t('summary', {
          distance: formatCount(detail.row.distanceKm, locale),
          legs: detail.row.legKm.map((km) => formatCount(km, locale)).join(' + '),
        })}
      </p>
      {last && (
        <dl className="stats">
          <dt>{t('columns.passengers')}</dt>
          <dd>{formatCount(last.outlook.passengers, locale)}</dd>
          <dt>{t('columns.loadFactor')}</dt>
          <dd>{formatPercentBp(last.outlook.loadFactorBp, locale)}</dd>
          <dt>{t('averageFare')}</dt>
          <dd>{formatMoney(last.averageFareCents, locale)}</dd>
          <dt>{t('routeDemand')}</dt>
          <dd>
            {formatCount(last.routeDemand, locale)} / {formatCount(last.marketDemand, locale)}
          </dd>
          <dt>{t('deniedBoardings')}</dt>
          <dd>{formatCount(last.deniedBoardings, locale)}</dd>
          <dt>{t('onTime')}</dt>
          <dd>
            {t('onTimeValue', {
              rate: formatPercentBp(last.onTimeBp, locale),
              count: last.cancelledFlights,
            })}
          </dd>
          <dt>
            {t('columns.profit')}{' '}
            {last.outlook.profitCents < 0 && <HelpButton topic="fix_losses" />}
          </dt>
          <dd className={last.outlook.profitCents < 0 ? 'tone-negative' : undefined}>
            {formatMoney(last.outlook.profitCents, locale)}
          </dd>
        </dl>
      )}

      <h3>{t('settings')}</h3>
      <div className="form">
        <div className="field">
          <span>{t('aircraft')}</span>
          <AssignmentEditor
            options={detail.configOptions}
            value={assignments}
            onChange={(value) => setDraft({ type: 'set_route_fleet', route, assignments: value })}
            fareFactorBandBp={detail.fareFactorBandBp}
          />
          {underScheduled.length > 0 && !draft && (
            <span className="tone-warning">
              {t('underScheduled', {
                trips: underScheduled
                  .map(
                    (a) =>
                      `${a.config.aircraftTypeCode} ${a.scheduledRoundTrips}/${a.weeklyRoundTrips}`,
                  )
                  .join(', '),
              })}{' '}
              <HelpButton topic="fix_schedule" />
            </span>
          )}
        </div>
        <FareLevelsEditor
          value={fareLevels}
          offered={detail.classesOffered}
          min={detail.minFareLevelBp}
          max={detail.maxFareLevelBp}
          onChange={(bp) => setDraft({ type: 'set_fare_levels', route, fare_levels_bp: bp })}
        />
        <label className="field">
          <span>{t('service', { class: t(`common:routeClass.${detail.row.routeClass}`) })}</span>
          <ServicePresetSelect
            value={servicePreset}
            onChange={(preset) => setDraft({ type: 'set_route_service', route, preset })}
          />
        </label>
        <DiscountEditor
          mode={discountMode}
          manualShareBp={10000 - protection}
          currentShareBp={detail.discountShareBp}
          demandFactor={detail.demandFactor}
          demandSeason={detail.demandSeason}
          isDrafting={draft?.type === 'set_discount_mode' || draft?.type === 'set_protection'}
          onChange={handleDiscount}
        />
        <label className="field">
          <span>
            {t('overbooking')}: <strong>{formatPercentBp(overbooking, locale)}</strong>
          </span>
          <input
            type="range"
            min={0}
            max={detail.maxOverbookingBp}
            step={OVERBOOKING_STEP_BP}
            value={overbooking}
            onChange={(event) =>
              setDraft({
                type: 'set_overbooking',
                route,
                overbooking_bp: Number(event.target.value),
              })
            }
          />
          <span className="hint">
            {t('overbookingHint')} <HelpButton topic="overbooking" />
          </span>
        </label>
      </div>
      {draft && (
        <>
          {estimate.isError ? (
            <ErrorNote error={estimate.error} />
          ) : (
            <EstimateTable estimate={estimate.data} isUpdating={estimate.isFetching} />
          )}
          <div className="button-row">
            <button type="button" onClick={() => setDraft(null)}>
              {t('common:cancel')}
            </button>
            <button
              type="button"
              className="primary"
              disabled={submit.isPending || estimate.isError}
              onClick={handleApply}
            >
              {t('apply')}
            </button>
          </div>
        </>
      )}
      {submit.isError && <ErrorNote error={submit.error} />}

      <h3>{t('ticketSales')}</h3>
      <TicketSalesTable rows={detail.ticketSales} />
      {detail.fareGroups.length > 0 && (
        <>
          <h3>{t('fareGroups.title')}</h3>
          <FareGroupTable groups={detail.fareGroups} />
        </>
      )}

      <h3>
        {t('markets.title')} <HelpButton topic="demand" />
      </h3>
      {!detail.hasIntel && <p className="hint">{t('markets.intelHint')}</p>}
      <div className="market-list">
        {detail.markets.map((m) => (
          <section key={`${m.fromStop}-${m.toStop}`} className="market-block">
            <div className="market-name">
              <strong>
                {m.fromCode}–{m.toCode}
              </strong>
              <span className="hint">{formatCount(m.distanceKm, locale)} km</span>
            </div>
            <dl className="stats market-stats">
              <dt>{t('markets.passengers')}</dt>
              <dd>
                {m.lastMonthPassengers === null
                  ? '–'
                  : `${formatCount(m.lastMonthPassengers, locale)} / ${formatCount(m.lastMonthDemand ?? 0, locale)}`}
              </dd>
              {m.carriers.length > 0 && (
                <>
                  <dt className="market-group">{t('markets.carriers')}</dt>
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
              <dt>{t('markets.baseFare')}</dt>
              <dd
                title={t('markets.buckets', {
                  fares: m.bucketFaresCents.map((c) => formatMoney(c, locale)).join(' / '),
                })}
              >
                {formatMoney(m.baseFareCents, locale)}
              </dd>
              <dt className="market-group">{t('markets.premiumFares')}</dt>
              <dd />
              {PREMIUM_DISPLAY_ORDER.map((c) => (
                <Fragment key={c}>
                  <dt className="market-sub">
                    {t(`fleet:cabinClass.${CABIN_CODES[c]}`)} ({CABIN_CODES[c]})
                  </dt>
                  <dd>
                    {detail.classesOffered[c] ? formatMoney(m.premiumFaresCents[c], locale) : '–'}
                  </dd>
                </Fragment>
              ))}
            </dl>
          </section>
        ))}
      </div>
      <p className="hint">{t('markets.hint')}</p>

      <h3>{t('segments.title')}</h3>
      <table className="data-table compact">
        <thead>
          <tr>
            <th>{t('segments.segment')}</th>
            <th className="numeric">{t('segments.seats')}</th>
            <th className="numeric">{t('segments.boarded')}</th>
            <th className="numeric">{t('columns.loadFactor')}</th>
          </tr>
        </thead>
        <tbody>
          {detail.segments.map((seg) => {
            const seats = seg.seats.reduce((sum, n) => sum + n, 0);
            const boarded = seg.boarded.reduce((sum, n) => sum + n, 0);
            return (
              <tr key={seg.segment}>
                <td>
                  {seg.fromCode}→{seg.toCode}
                </td>
                <td className="numeric">{formatSeats(seg.seats) || '–'}</td>
                <td className="numeric">{formatSeats(seg.boarded) || '–'}</td>
                <td className="numeric">
                  {seats > 0
                    ? formatPercentBp(Math.round((boarded * 10_000) / seats), locale)
                    : '–'}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>

      {detail.demandOutlook.length > 0 && (
        <>
          <h3>
            {t('common:demandOutlook.title')} <HelpButton topic="seasons" />
          </h3>
          <DemandOutlookChart outlook={detail.demandOutlook} />
        </>
      )}

      {detail.history.length > 0 && (
        <>
          <h3>{t('history')}</h3>
          <EChart option={chartOption} height={200} label={t('history')} />
        </>
      )}

      <div className="button-row danger-zone">
        {isClosing ? (
          <>
            <span className="hint">{t('closeConfirm')}</span>
            <button type="button" onClick={() => setIsClosing(false)}>
              {t('common:cancel')}
            </button>
            <button type="button" className="danger" onClick={handleClose}>
              {t('closeRoute')}
            </button>
          </>
        ) : (
          <button type="button" className="danger" onClick={() => setIsClosing(true)}>
            {t('closeRoute')}
          </button>
        )}
      </div>
    </div>
  );
}
