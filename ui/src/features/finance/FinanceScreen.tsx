import { type FormEvent, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { RouteClass } from '../../bindings/RouteClass';
import type { ServiceDefaults } from '../../bindings/ServiceDefaults';
import type { ServicePreset } from '../../bindings/ServicePreset';
import { EChart } from '../../components/EChart';
import { StatCard } from '../../components/StatCard';
import { timeSeriesOption } from '../../components/chartOptions';
import { useHistory, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';

/** Service presets in display order. */
const PRESETS: ServicePreset[] = ['low_cost', 'standard', 'premium'];

/** Route classes with their key in {@link ServiceDefaults}. */
const ROUTE_CLASSES: ReadonlyArray<readonly [RouteClass, keyof ServiceDefaults]> = [
  ['regional', 'regional'],
  ['continental', 'continental'],
  ['long_haul', 'longHaul'],
];

/** Props of {@link FinanceScreen}. */
export type FinanceScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/**
 * Company finances: cash, debt and credit, borrowing and repaying, the
 * service preset and month-by-month charts.
 */
export function FinanceScreen({ overview }: FinanceScreenProps) {
  const { t } = useTranslation('finance');
  const locale = useLocale();
  const history = useHistory();
  const submit = useSubmitCommand();
  const [amount, setAmount] = useState('');
  const compact = (cents: number) => formatMoney(cents, locale, true);

  const amountCents = Math.round(Number(amount) * 100);
  const isAmountValid = Number.isFinite(amountCents) && amountCents > 0;
  const handleLoan = (kind: 'borrow' | 'repay') => (event?: FormEvent) => {
    event?.preventDefault();
    if (isAmountValid) {
      submit.mutate(
        { type: kind, airline: overview.airline, amount_cents: amountCents },
        { onSuccess: () => setAmount('') },
      );
    }
  };

  const charts = useMemo(() => {
    const points = history.data ?? [];
    const months = points.map((p) => t('common:shortDate', p.date));
    const format = (cents: number) => formatMoney(cents, locale, true);
    return {
      balance: timeSeriesOption(
        months,
        [
          { name: t('cash'), values: points.map((p) => p.cashCents) },
          { name: t('debt'), values: points.map((p) => p.debtCents) },
        ],
        format,
      ),
      results: timeSeriesOption(
        months,
        [
          { name: t('revenue'), values: points.map((p) => p.totals.revenueCents) },
          { name: t('costs'), values: points.map((p) => p.totals.costsCents) },
          { name: t('profit'), values: points.map((p) => p.totals.profitCents), kind: 'bar' },
        ],
        format,
      ),
    };
  }, [history.data, t, locale]);

  return (
    <section className="page">
      <header className="screen-header">
        <h1>{t('title')}</h1>
      </header>
      <div className="stat-grid">
        <StatCard
          label={t('cash')}
          value={compact(overview.cashCents)}
          tone={overview.cashCents < 0 ? 'negative' : undefined}
        />
        <StatCard label={t('debt')} value={compact(overview.debtCents)} />
        <StatCard
          label={t('creditLimit')}
          value={compact(overview.creditLimitCents)}
          detail={t('headroom', {
            amount: compact(Math.max(0, overview.creditLimitCents - overview.debtCents)),
          })}
        />
        <StatCard
          label={t('interest')}
          value={formatPercentBp(overview.interestBpPerYear, locale)}
          detail={t('perYear')}
        />
        <StatCard label={t('scores')} value={`${overview.serviceScore} / ${overview.brandScore}`} />
      </div>

      <div className="columns">
        <section>
          <h2>{t('loans')}</h2>
          <form className="form" onSubmit={handleLoan('borrow')}>
            <label className="field">
              <span>{t('amount')}</span>
              <input
                type="number"
                min={0}
                step={100000}
                value={amount}
                onChange={(event) => setAmount(event.target.value)}
              />
            </label>
            <div className="button-row">
              <button type="submit" disabled={!isAmountValid || submit.isPending}>
                {t('borrow')}
              </button>
              <button
                type="button"
                disabled={!isAmountValid || submit.isPending}
                onClick={() => handleLoan('repay')()}
              >
                {t('repay')}
              </button>
            </div>
            <p className="hint">{t('loanHint')}</p>
          </form>
          <h2>{t('serviceDefaults')}</h2>
          <p className="hint">
            {t('serviceDefaultsHint', {
              regional: formatCount(overview.regionalMaxKm, locale),
              continental: formatCount(overview.continentalMaxKm, locale),
            })}
          </p>
          {ROUTE_CLASSES.map(([routeClass, key]) => (
            <div key={routeClass} className="service-default">
              <span>{t(`common:routeClass.${routeClass}`)}</span>
              <div
                className="segmented"
                role="group"
                aria-label={t(`common:routeClass.${routeClass}`)}
              >
                {PRESETS.map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    aria-pressed={overview.serviceDefaults[key] === preset}
                    disabled={submit.isPending}
                    onClick={() =>
                      submit.mutate({
                        type: 'set_service_default',
                        airline: overview.airline,
                        route_class: routeClass,
                        preset,
                      })
                    }
                  >
                    {t(`common:servicePreset.${preset}`)}
                  </button>
                ))}
              </div>
            </div>
          ))}
          <ul className="hint preset-hints">
            {PRESETS.map((preset) => (
              <li key={preset}>
                <strong>{t(`common:servicePreset.${preset}`)}</strong>: {t(`presetHint.${preset}`)}
              </li>
            ))}
          </ul>
          {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}
        </section>
        <section>
          {history.data && history.data.length > 0 ? (
            <>
              <h2>{t('balanceChart')}</h2>
              <EChart option={charts.balance} label={t('balanceChart')} />
              <h2>{t('resultsChart')}</h2>
              <EChart option={charts.results} label={t('resultsChart')} />
            </>
          ) : (
            <p className="empty">{t('noHistory')}</p>
          )}
        </section>
      </div>
    </section>
  );
}
