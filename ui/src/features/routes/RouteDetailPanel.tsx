import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Command } from '../../bindings/Command';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
import type { RouteDetail } from '../../bindings/RouteDetail';
import type { RouteId } from '../../bindings/RouteId';
import type { ServicePreset } from '../../bindings/ServicePreset';
import { EChart } from '../../components/EChart';
import { EstimateTable } from '../../components/EstimateTable';
import { FareLevelSlider } from '../../components/FareLevelSlider';
import { timeSeriesOption } from '../../components/chartOptions';
import { useEstimate, useRouteDetail, useSubmitCommand } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { CABIN_CODES, formatSeats } from '../fleet/configLabel';
import { AssignmentEditor } from './AssignmentEditor';

/** Slider step of the protection share. Unit: basis points. */
const PROTECTION_STEP_BP = 500;
/** Slider step of the overbooking rate. Unit: basis points. */
const OVERBOOKING_STEP_BP = 50;
/** Service presets in the order the form lists them. */
const SERVICE_PRESETS: ServicePreset[] = ['low_cost', 'standard', 'premium'];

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
    return <p className="error">{errorMessage(detail.error)}</p>;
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

  const fareLevel = draft?.type === 'set_fare_level' ? draft.fare_level_bp : detail.row.fareLevelBp;
  const assignments: RouteAssignment[] =
    draft?.type === 'set_route_fleet'
      ? draft.assignments
      : detail.row.assignments.map((a) => ({
          config: a.config.config,
          weeklyRoundTrips: a.weeklyRoundTrips,
        }));
  const underScheduled = detail.row.assignments.filter(
    (a) => a.scheduledRoundTrips < a.weeklyRoundTrips,
  );
  const protection = draft?.type === 'set_protection' ? draft.protection_bp : detail.protectionBp;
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
          <dt>{t('columns.profit')}</dt>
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
              })}
            </span>
          )}
        </div>
        <FareLevelSlider
          value={fareLevel}
          min={detail.minFareLevelBp}
          max={detail.maxFareLevelBp}
          onChange={(bp) => setDraft({ type: 'set_fare_level', route, fare_level_bp: bp })}
        />
        <label className="field">
          <span>{t('service', { class: t(`common:routeClass.${detail.row.routeClass}`) })}</span>
          <select
            value={servicePreset}
            onChange={(event) =>
              setDraft({
                type: 'set_route_service',
                route,
                preset: event.target.value as ServicePreset,
              })
            }
          >
            {SERVICE_PRESETS.map((preset) => (
              <option key={preset} value={preset}>
                {t(`common:servicePreset.${preset}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>
            {t('protection')}: <strong>{formatPercentBp(protection, locale, 0)}</strong>
          </span>
          <input
            type="range"
            min={0}
            max={10000}
            step={PROTECTION_STEP_BP}
            value={protection}
            onChange={(event) =>
              setDraft({ type: 'set_protection', route, protection_bp: Number(event.target.value) })
            }
          />
          <span className="hint">{t('protectionHint')}</span>
        </label>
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
          <span className="hint">{t('overbookingHint')}</span>
        </label>
      </div>
      {draft && (
        <>
          {estimate.isError ? (
            <p className="error">{errorMessage(estimate.error)}</p>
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
      {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}

      <h3>{t('markets.title')}</h3>
      <table className="data-table compact">
        <thead>
          <tr>
            <th>{t('markets.market')}</th>
            <th className="numeric">{t('markets.baseFare')}</th>
            <th className="numeric">{t('markets.premiumFares')}</th>
            <th className="numeric">{t('markets.passengers')}</th>
          </tr>
        </thead>
        <tbody>
          {detail.markets.map((m) => (
            <tr key={`${m.fromStop}-${m.toStop}`}>
              <td>
                {m.fromCode}–{m.toCode}
              </td>
              <td
                className="numeric"
                title={t('markets.buckets', {
                  fares: m.bucketFaresCents.map((c) => formatMoney(c, locale)).join(' / '),
                })}
              >
                {formatMoney(m.baseFareCents, locale)}
              </td>
              <td className="numeric">
                {m.premiumFaresCents
                  .map((c, i) => `${CABIN_CODES[i]} ${formatMoney(c, locale, true)}`)
                  .reverse()
                  .join(' · ')}
              </td>
              <td className="numeric">
                {m.lastMonthPassengers === null
                  ? '–'
                  : `${formatCount(m.lastMonthPassengers, locale)} / ${formatCount(m.lastMonthDemand ?? 0, locale)}`}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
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
