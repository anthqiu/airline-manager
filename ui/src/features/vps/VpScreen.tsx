import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { VpPlan } from '../../bindings/VpPlan';
import type { VpRow } from '../../bindings/VpRow';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { useCompetitors, useSubmitCommand, useVpOverview } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { formatMoney, formatPercentBp } from '../../utils/format';
import { describeCommand } from '../game/describeCommand';
import { useCommandLabels } from '../game/useCommandLabels';

/** Skill a new VP is offered at before the player picks one. */
const DEFAULT_SKILL = 3;

/**
 * The VP screen: hire AI managers to run pricing, network, fleet, finance
 * or airport business, choose their skill and pay plan, and see what they did last month.
 */
export function VpScreen() {
  const { t } = useTranslation('vps');
  const locale = useLocale();
  const overview = useVpOverview();
  const competitors = useCompetitors();
  const player = competitors.data?.find((c) => c.isSelf)?.airline;

  if (!overview.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const data = overview.data;
  const shareSalary = formatPercentBp(data.revenueShareSalaryBp, locale, 0);
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="vps" />
        </h1>
      </header>
      <p className="hint">{t('intro')}</p>
      <p className="hint">
        {t('payHint', {
          salaryShare: shareSalary,
          lowShare: formatPercentBp(data.revenueShareBp[0] ?? 0, locale, 2),
          highShare: formatPercentBp(
            data.revenueShareBp[data.revenueShareBp.length - 1] ?? 0,
            locale,
            2,
          ),
        })}
      </p>
      <p>{t('costLastMonth', { amount: formatMoney(data.costLastMonthCents, locale) })}</p>
      <div className="vp-list">
        {data.roles.map((row) => (
          <VpCard
            key={row.role}
            row={row}
            maxSkill={data.maxSkill}
            player={player}
            isIntel={row.role === data.intelRole}
          />
        ))}
      </div>
    </section>
  );
}

/** Props of {@link VpCard}. */
type VpCardProps = {
  /** The role and its VP. */
  row: VpRow;
  /** Highest skill level. */
  maxSkill: number;
  /** The player's airline, once known. */
  player: number | undefined;
  /** Whether this role's VP also unlocks competitor details. */
  isIntel: boolean;
};

/** One role: its VP, the hiring controls and last month's actions. */
function VpCard({ row, maxSkill, player, isIntel }: VpCardProps) {
  const { t } = useTranslation('vps');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const labels = useCommandLabels();
  const [skill, setSkill] = useState(row.vp?.skill ?? DEFAULT_SKILL);
  const [plan, setPlan] = useState<VpPlan>(row.vp?.plan ?? 'salary');
  const costs = plan === 'salary' ? row.salaryCents : row.revenueShareCents;
  const cost = costs[skill - 1] ?? 0;
  const isChanged = !row.vp || row.vp.skill !== skill || row.vp.plan !== plan;

  const hire = () => {
    if (player !== undefined) {
      submit.mutate({ type: 'hire_vp', airline: player, role: row.role, skill, plan });
    }
  };
  const fire = () => {
    if (player !== undefined) {
      submit.mutate({ type: 'fire_vp', airline: player, role: row.role });
    }
  };

  return (
    <article className="vp-card">
      <header>
        <h2>{t(`roles.${row.role}.name`)}</h2>
        {row.vp ? (
          <span className="chip">
            {t('hired', { skill: row.vp.skill, plan: t(`plans.${row.vp.plan}`) })}
          </span>
        ) : (
          <span className="chip muted">{t('notHired')}</span>
        )}
      </header>
      <p className="hint">{t(`roles.${row.role}.does`)}</p>
      {isIntel && <p className="hint">{t('intel')}</p>}
      <div className="vp-controls">
        <label>
          {t('skill')}{' '}
          <select value={skill} onChange={(event) => setSkill(Number(event.target.value))}>
            {Array.from({ length: maxSkill }, (_, i) => i + 1).map((level) => (
              <option key={level} value={level}>
                {t('skillLevel', { level })}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t('plan')}{' '}
          <select value={plan} onChange={(event) => setPlan(event.target.value as VpPlan)}>
            <option value="salary">{t('plans.salary')}</option>
            <option value="revenue_share">{t('plans.revenue_share')}</option>
          </select>
        </label>
        <span>{t('monthlyCost', { amount: formatMoney(cost, locale) })}</span>
        <button type="button" disabled={!isChanged || submit.isPending} onClick={hire}>
          {row.vp ? t('update') : t('hire')}
        </button>
        {row.vp && (
          <button type="button" disabled={submit.isPending} onClick={fire}>
            {t('fire')}
          </button>
        )}
      </div>
      <p className="hint">{t('skillHint')}</p>
      {row.actionsLastMonth.length > 0 ? (
        <details>
          <summary>{t('actions', { count: row.actionsLastMonth.length })}</summary>
          <ul className="vp-actions">
            {row.actionsLastMonth.map((command, index) => (
              <li key={index}>{describeCommand(command, t, labels, locale)}</li>
            ))}
          </ul>
        </details>
      ) : (
        row.vp && <p className="hint">{t('noActions')}</p>
      )}
      {submit.isError && <ErrorNote error={submit.error} />}
    </article>
  );
}
