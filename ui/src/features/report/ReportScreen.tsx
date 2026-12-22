import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { Ledger } from '../../bindings/Ledger';
import type { MonthlyReport } from '../../bindings/MonthlyReport';
import type { ReportRoute } from '../../bindings/ReportRoute';
import type { TurnEvent } from '../../bindings/TurnEvent';
import { HelpButton } from '../../components/HelpButton';
import { StatCard } from '../../components/StatCard';
import { TicketSalesTable } from '../../components/TicketSalesTable';
import { useHistory, useReport } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import {
  formatCount,
  formatDecimal,
  formatDuration,
  formatMoney,
  formatPercentBp,
} from '../../utils/format';
import { useCommandLabels } from '../game/useCommandLabels';
import { describeEvent } from './describeEvent';
import { eventHelpTopic } from './eventHelp';

/** Routes listed in the best and worst lists. */
const ROUTES_LISTED = 5;

/** Ledger lines that are revenue, in display order. */
const REVENUE_LINES = [
  'ticket_revenue_cents',
  'ancillary_revenue_cents',
  'property_revenue_cents',
] as const;

/** Ledger lines that are costs, in display order. */
const COST_LINES = [
  'fuel_cents',
  'airport_fees_cents',
  'navigation_cents',
  'handling_cents',
  'crew_cents',
  'maintenance_cents',
  'service_cents',
  'distribution_cents',
  'compensation_cents',
  'aircraft_rent_cents',
  'depreciation_cents',
  'overhead_cents',
  'marketing_cents',
  'lease_penalty_cents',
  'interest_cents',
  'aircraft_sale_loss_cents',
  'modification_cents',
  'checks_cents',
  'disruption_cents',
  'management_cents',
  'storage_cents',
  'property_cents',
  'sponsorship_cents',
  'property_sale_loss_cents',
] as const satisfies readonly (keyof Ledger)[];

/** The monthly report: headline numbers, profit and loss, best and worst routes and events. */
export function ReportScreen() {
  const { t } = useTranslation('report');
  const reportIndex = useUiStore((s) => s.reportIndex);
  const setReportIndex = useUiStore((s) => s.setReportIndex);
  const history = useHistory();
  const report = useReport(reportIndex ?? undefined);
  const count = history.data?.length ?? 0;
  const shownIndex = reportIndex ?? count - 1;

  if (report.isError) {
    return <div className="status">{errorMessage(report.error)}</div>;
  }
  if (report.isPending) {
    return <div className="status">{t('common:loading')}</div>;
  }
  if (!report.data) {
    return (
      <section className="page">
        <h1>
          {t('title')} <HelpButton topic="report" />
        </h1>
        <p className="empty">{t('none')}</p>
      </section>
    );
  }
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('titleFor', report.data.date)} <HelpButton topic="report" />
        </h1>
        <div className="button-row">
          <button
            type="button"
            disabled={shownIndex <= 0}
            onClick={() => setReportIndex(shownIndex - 1)}
          >
            {t('previous')}
          </button>
          <button
            type="button"
            disabled={shownIndex >= count - 1}
            onClick={() => setReportIndex(shownIndex + 1 >= count - 1 ? null : shownIndex + 1)}
          >
            {t('next')}
          </button>
        </div>
      </header>
      <ReportBody report={report.data} />
    </section>
  );
}

/** The content of one report. */
function ReportBody({ report }: { report: MonthlyReport }) {
  const { t } = useTranslation('report');
  const locale = useLocale();
  const openRoute = useUiStore((s) => s.openRoute);
  const money = (cents: number) => formatMoney(cents, locale);
  const compact = (cents: number) => formatMoney(cents, locale, true);
  const { best, worst } = useMemo(() => rankRoutes(report.routes), [report.routes]);

  const routeList = (routes: ReportRoute[]) => (
    <ol className="route-rank">
      {routes.map((r) => (
        <li key={r.route}>
          <button type="button" className="link-button" onClick={() => openRoute(r.route)}>
            {r.stopCodes.join('–')}
          </button>
          <span className="hint">{formatPercentBp(r.month.outlook.loadFactorBp, locale, 0)}</span>
          <span className={r.month.outlook.profitCents < 0 ? 'tone-negative' : 'tone-positive'}>
            {compact(r.month.outlook.profitCents)}
          </span>
        </li>
      ))}
    </ol>
  );

  return (
    <>
      <div className="stat-grid">
        <StatCard label={t('revenue')} value={compact(report.totals.revenueCents)} />
        <StatCard label={t('costs')} value={compact(report.totals.costsCents)} />
        <StatCard
          label={t('profit')}
          value={compact(report.totals.profitCents)}
          tone={report.totals.profitCents < 0 ? 'negative' : 'positive'}
        />
        <StatCard
          label={t('cash')}
          help={report.cashCents < 0 ? 'fix_cash' : undefined}
          value={compact(report.cashCents)}
          detail={t('cashFlow', { amount: compact(report.totals.cashFlowCents) })}
          tone={report.cashCents < 0 ? 'negative' : undefined}
        />
        <StatCard label={t('passengers')} value={formatCount(report.passengers, locale)} />
        <StatCard
          label={t('loadFactor')}
          help="fix_empty_seats"
          value={formatPercentBp(report.loadFactorBp, locale)}
          detail={t('deniedBoardings', { count: report.deniedBoardings })}
        />
        <StatCard
          label={t('departures')}
          value={formatCount(report.departures, locale)}
          detail={t('utilization', { hours: formatDuration(report.utilizationMinutesPerDay) })}
        />
        <StatCard
          label={t('onTime')}
          help="fix_punctuality"
          value={formatPercentBp(report.onTimeBp, locale)}
          detail={t(report.flightsCancelledByEvents > 0 ? 'onTimeDetailEvents' : 'onTimeDetail', {
            count: report.flightsCancelled,
            events: report.flightsCancelledByEvents,
            failures: report.technicalFailures,
          })}
          tone={report.onTimeBp < 7000 ? 'negative' : undefined}
        />
        <StatCard
          label={t('scores')}
          help="reputation"
          value={`${report.serviceScore} / ${report.brandScore}`}
          detail={t('indices', {
            business: formatDecimal(report.businessIndex, locale),
            fuel: formatDecimal(report.fuelIndex, locale),
          })}
        />
      </div>

      <div className="columns">
        <section>
          <h2>{t('pnl')}</h2>
          <table className="pnl-table">
            <tbody>
              {REVENUE_LINES.map((line) => (
                <tr key={line}>
                  <th scope="row">{t(`ledger.${line}`)}</th>
                  <td className="numeric">{money(report.ledger[line])}</td>
                </tr>
              ))}
              <tr className="total">
                <th scope="row">{t('revenue')}</th>
                <td className="numeric">{money(report.totals.revenueCents)}</td>
              </tr>
              {COST_LINES.filter((line) => report.ledger[line] !== 0).map((line) => (
                <tr key={line}>
                  <th scope="row">{t(`ledger.${line}`)}</th>
                  <td className="numeric">−{money(report.ledger[line])}</td>
                </tr>
              ))}
              <tr className="total">
                <th scope="row">{t('costs')}</th>
                <td className="numeric">−{money(report.totals.costsCents)}</td>
              </tr>
              <tr className="total">
                <th scope="row">{t('profit')}</th>
                <td className={report.totals.profitCents < 0 ? 'numeric tone-negative' : 'numeric'}>
                  {money(report.totals.profitCents)}
                </td>
              </tr>
            </tbody>
          </table>
          <h3>{t('cashMovements')}</h3>
          <dl className="stats">
            <dt>{t('netBorrowing')}</dt>
            <dd>{money(report.netBorrowingCents)}</dd>
            <dt>{t('aircraftPurchases')}</dt>
            <dd>{money(report.aircraftPurchasesCents)}</dd>
            <dt>{t('aircraftSales')}</dt>
            <dd>{money(report.aircraftSalesCents)}</dd>
            <dt>{t('debt')}</dt>
            <dd>{money(report.debtCents)}</dd>
          </dl>
          <h3>{t('ticketSales')}</h3>
          <TicketSalesTable rows={report.ticketSales} />
        </section>
        <section>
          <h2>{t('bestRoutes')}</h2>
          {best.length > 0 ? routeList(best) : <p className="empty">{t('noRoutes')}</p>}
          {worst.length > 0 && (
            <>
              <h2>
                {t('worstRoutes')} <HelpButton topic="fix_losses" />
              </h2>
              {routeList(worst)}
            </>
          )}
          <h2>{t('eventsTitle')}</h2>
          {report.events.length === 0 ? (
            <p className="empty">{t('noEvents')}</p>
          ) : (
            <ul className="event-list">
              {report.events.map((event, index) => (
                <EventLine
                  key={index}
                  event={event}
                  // Several events of one kind are common; one question mark is enough.
                  isFirstOfKind={report.events.findIndex((e) => e.kind === event.kind) === index}
                />
              ))}
            </ul>
          )}
        </section>
      </div>
    </>
  );
}

/** Props of {@link EventLine}. */
type EventLineProps = {
  /** The event. */
  event: TurnEvent;
  /** Whether no earlier line is about the same kind of event. */
  isFirstOfKind: boolean;
};

/** One line of the event list, with a question mark if the manual can help with it. */
function EventLine({ event, isFirstOfKind }: EventLineProps) {
  const { t } = useTranslation('report');
  const locale = useLocale();
  const labels = useCommandLabels();
  const topic = isFirstOfKind ? eventHelpTopic(event) : null;
  return (
    <li>
      {describeEvent(event, t, labels, locale)} {topic && <HelpButton topic={topic} />}
    </li>
  );
}

/**
 * Splits the routes into the most and least profitable for display. Routes
 * in the best list are not repeated in the worst list.
 */
function rankRoutes(routes: ReportRoute[]): { best: ReportRoute[]; worst: ReportRoute[] } {
  const sorted = [...routes].sort(
    (a, b) => b.month.outlook.profitCents - a.month.outlook.profitCents || a.route - b.route,
  );
  const best = sorted.slice(0, ROUTES_LISTED);
  const worst = sorted.slice(ROUTES_LISTED).slice(-ROUTES_LISTED).reverse();
  return { best, worst };
}
