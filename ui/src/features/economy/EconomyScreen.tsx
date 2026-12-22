import { useCallback, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { EconomyPhase } from '../../bindings/EconomyPhase';
import type { EventFrequency } from '../../bindings/EventFrequency';
import type { IndexOutlook } from '../../bindings/IndexOutlook';
import { HelpButton } from '../../components/HelpButton';
import { EChart } from '../../components/EChart';
import { StatCard } from '../../components/StatCard';
import { type ForecastSeries, forecastOption } from '../../components/chartOptions';
import { useEconomyOutlook, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatDecimal } from '../../utils/format';
import { useCommandLabels } from '../game/useCommandLabels';
import { SeasonChart } from './SeasonChart';
import { describeWorldEvent } from './describeWorldEvent';
import { EVENT_FREQUENCIES } from './eventFrequencies';

/** Past months shown in the index charts. */
const HISTORY_MONTHS = 60;

/** Tone of the stat card for each phase of the cycle. */
const PHASE_TONE: Record<EconomyPhase, 'positive' | 'negative' | 'warning' | undefined> = {
  expansion: 'positive',
  slowdown: 'warning',
  recession: 'negative',
  recovery: undefined,
};

/** Formats a fraction per year as a signed percentage. */
function formatGrowth(value: number, locale: string): string {
  return new Intl.NumberFormat(locale, {
    style: 'percent',
    signDisplay: 'exceptZero',
    maximumFractionDigits: 1,
  }).format(value);
}

/** Turns an index outlook into a chart series. */
function toSeries(name: string, outlook: IndexOutlook): ForecastSeries {
  return {
    name,
    history: outlook.history.slice(-HISTORY_MONTHS).map((p) => p.value),
    expected: outlook.forecast.map((f) => f.point.expected),
    low: outlook.forecast.map((f) => f.point.low),
    high: outlook.forecast.map((f) => f.point.high),
  };
}

/**
 * The economy screen: the world business cycle and fuel price with their
 * history and forecast, each economic region, and the season curves that
 * shape demand through the year, with tips on matching capacity to them,
 * and the random events of the last month with their setting.
 */
export function EconomyScreen() {
  const { t } = useTranslation('economy');
  const locale = useLocale();
  /** Formats an index (1.0 = neutral) with two decimals. */
  const formatIndex = useCallback((value: number) => formatDecimal(value, locale), [locale]);
  const outlook = useEconomyOutlook();
  const submit = useSubmitCommand();
  const labels = useCommandLabels();
  const [curve, setCurve] = useState<string | null>(null);

  const charts = useMemo(() => {
    if (!outlook.data) {
      return null;
    }
    const o = outlook.data;
    const historyMonths = o.world.history
      .slice(-HISTORY_MONTHS)
      .map((p) => t('common:shortDate', p.date));
    const forecastMonths = o.world.forecast.map((f) => t('common:shortDate', f.date));
    return {
      world: forecastOption(
        historyMonths,
        forecastMonths,
        [toSeries(t('worldIndex'), o.world), toSeries(t('fuelIndex'), o.fuel)],
        formatIndex,
        { baseline: 1 },
      ),
      regions: forecastOption(
        historyMonths,
        forecastMonths,
        o.regions.map((r) => toSeries(t(`region.${r.key}`), r.index)),
        formatIndex,
        { showBands: false, baseline: 1 },
      ),
    };
  }, [formatIndex, outlook.data, t]);

  if (outlook.isPending) {
    return <div className="status">{t('common:loading')}</div>;
  }
  if (outlook.isError) {
    return <div className="status">{errorMessage(outlook.error)}</div>;
  }
  const o = outlook.data;
  // Leisure curves some city follows, most common first.
  const leisureCurves = o.seasonCurves
    .filter((c) => c.name !== o.businessCurve && c.cities > 0)
    .sort((a, b) => b.cities - a.cities);
  const selectedCurve = curve ?? leisureCurves[0]?.name ?? null;
  const shown = o.seasonCurves.filter(
    (c) => c.name === o.businessCurve || c.name === selectedCurve,
  );
  const yearAhead = (index: IndexOutlook) => index.forecast[index.forecast.length - 1]?.point;

  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="economy" />
        </h1>
        <span className="hint">{t('nextMonth', o.nextMonth)}</span>
      </header>
      <div className="stat-grid">
        <StatCard
          label={t('worldIndex')}
          value={formatIndex(o.world.current)}
          tone={PHASE_TONE[o.world.phase]}
          detail={t(`phase.${o.world.phase}`)}
        />
        <StatCard
          label={t('fuelIndex')}
          value={formatIndex(o.fuel.current)}
          detail={t('inAYear', {
            value: formatIndex(yearAhead(o.fuel)?.expected ?? o.fuel.current),
          })}
        />
        <StatCard
          label={t('demandGrowth')}
          value={formatGrowth(o.demandGrowthPerYear, locale)}
          detail={t('perYear')}
        />
      </div>

      <section>
        <h2>{t('worldChart')}</h2>
        <p className="hint">{t('worldHint')}</p>
        {charts && <EChart option={charts.world} label={t('worldChart')} height={260} />}
      </section>

      <section>
        <h2>{t('regions')}</h2>
        {charts && <EChart option={charts.regions} label={t('regions')} height={260} />}
        <table className="pnl-table">
          <thead>
            <tr>
              <th>{t('regionColumn')}</th>
              <th className="numeric">{t('index')}</th>
              <th>{t('phaseColumn')}</th>
              <th className="numeric">{t('yearAhead')}</th>
              <th className="numeric">{t('growthOffset')}</th>
              <th className="numeric">{t('cities')}</th>
            </tr>
          </thead>
          <tbody>
            {o.regions.map((r) => {
              const ahead = yearAhead(r.index);
              return (
                <tr key={r.key}>
                  <td>{t(`region.${r.key}`)}</td>
                  <td className="numeric">{formatIndex(r.index.current)}</td>
                  <td
                    className={
                      PHASE_TONE[r.index.phase] ? `tone-${PHASE_TONE[r.index.phase]}` : undefined
                    }
                  >
                    {t(`phase.${r.index.phase}`)}
                  </td>
                  <td className="numeric">
                    {ahead
                      ? t('band', {
                          expected: formatIndex(ahead.expected),
                          low: formatIndex(ahead.low),
                          high: formatIndex(ahead.high),
                        })
                      : '-'}
                  </td>
                  <td className="numeric">{formatGrowth(r.growthOffsetPerYear, locale)}</td>
                  <td className="numeric">{formatCount(r.cities, locale)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </section>

      <section>
        <h2>
          {t('seasons')} <HelpButton topic="seasons" />
        </h2>
        <p className="hint">{t('seasonsHint')}</p>
        <label className="field">
          <span>{t('leisureCurvePicker')}</span>
          <select value={selectedCurve ?? ''} onChange={(event) => setCurve(event.target.value)}>
            {leisureCurves.map((c) => (
              <option key={c.name} value={c.name}>
                {t('curveOption', { name: t(`curve.${c.name}`), count: c.cities })}
              </option>
            ))}
          </select>
        </label>
        <SeasonChart
          curves={shown.map((c) => ({ name: t(`curve.${c.name}`), factors: c.factors }))}
          label={t('seasons')}
        />
        <h3>{t('tipsTitle')}</h3>
        <ul className="tips">
          <li>{t('tipPeak')}</li>
          <li>{t('tipTrough')}</li>
          <li>{t('tipCycle')}</li>
        </ul>
      </section>

      <section>
        <h2>
          {t('events.title')} <HelpButton topic="events" />
        </h2>
        <p className="hint">{t('events.hint')}</p>
        <label className="field">
          <span>{t('events.frequency')}</span>
          <select
            value={o.randomEvents}
            disabled={submit.isPending}
            onChange={(event) =>
              submit.mutate({
                type: 'set_random_events',
                airline: o.player,
                frequency: event.target.value as EventFrequency,
              })
            }
          >
            {EVENT_FREQUENCIES.map((f) => (
              <option key={f} value={f}>
                {t(`events.frequencyOption.${f}`)}
              </option>
            ))}
          </select>
          <span className="hint">{t('events.frequencyHint')}</span>
        </label>
        {o.events.length === 0 ? (
          <p className="hint">{t('events.none')}</p>
        ) : (
          <ul className="event-list">
            {o.events.map((view, index) => (
              <li key={index}>
                {describeWorldEvent(view.event, t, labels.airport, locale)}
                {view.event.demandCutBp > 0 && <span className="chip">{t('events.ongoing')}</span>}
                {view.playerAirports > 0 && (
                  <span className="chip tone-warning">
                    {t('events.yourAirports', { count: view.playerAirports })}
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>
    </section>
  );
}
