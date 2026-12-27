import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { AirlineId } from '../../bindings/AirlineId';
import type { Command } from '../../bindings/Command';
import type { FleetTerms } from '../../bindings/FleetTerms';
import { ErrorNote } from '../../components/ErrorNote';
import { HelpButton } from '../../components/HelpButton';
import { useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import type { AcquireMode } from './acquireMode';
import { CabinSection } from './CabinSection';
import { LeaseTermField } from './LeaseTermField';
import { suggestedDraft, useCabinDraft } from './useCabinDraft';

/** Props of {@link OrderPanel}. */
export type OrderPanelProps = {
  /** The subpage: buy or lease a new aircraft. */
  mode: Exclude<AcquireMode, 'used'>;
  /** The aircraft type. */
  type: AircraftTypeInfo;
  /** Contract terms from the catalogue. */
  terms: FleetTerms;
  /** The player's airline. */
  airline: AirlineId;
};

/**
 * The order of one new aircraft: lease term, the cabin and retrofits, the
 * first checks, the price, and the order button.
 */
export function OrderPanel({ mode, type, terms, airline }: OrderPanelProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const [termTurns, setTermTurns] = useState(terms.dryLeaseMinTermTurns);
  const { draft, setDraft, preview, layout } = useCabinDraft(type, suggestedDraft(type));
  const retrofitCents = preview.data?.retrofitPriceCents ?? 0;

  const command: Command | null =
    layout === null
      ? null
      : mode === 'lease'
        ? {
            type: 'lease_aircraft',
            airline,
            aircraft_type: type.id,
            term_turns: termTurns,
            age_years: 0,
            cabin: layout,
            retrofits: draft.retrofits,
          }
        : {
            type: 'buy_aircraft',
            airline,
            aircraft_type: type.id,
            age_years: 0,
            cabin: layout,
            retrofits: draft.retrofits,
          };

  const handleOrder = () => {
    if (!command) {
      return;
    }
    submit.mutate(command, {
      onSuccess: () =>
        useUiStore
          .getState()
          .showNotice(t(mode === 'lease' ? 'leaseQueued' : 'buyQueued', { type: type.typeCode })),
    });
  };

  return (
    <section className="order-panel">
      <h3>
        {type.typeCode} <span className="hint">{type.name}</span>
      </h3>
      <dl className="stats">
        <dt>{t('spec.speed')}</dt>
        <dd>{formatCount(type.cruiseKmh, locale)} km/h</dd>
        <dt>{t('spec.turnaround')}</dt>
        <dd>{t('minutes', { count: type.minTurnaroundMinutes })}</dd>
        <dt>{t('spec.cabinClasses')}</dt>
        <dd>{t(`body.${type.body}`)}</dd>
      </dl>
      {mode === 'lease' && (
        <LeaseTermField
          value={termTurns}
          min={terms.dryLeaseMinTermTurns}
          onChange={setTermTurns}
        />
      )}

      <CabinSection
        type={type}
        terms={terms.retrofits}
        draft={draft}
        onChange={setDraft}
        preview={preview.data}
      />

      <h4>
        {t('used.firstChecks')} <HelpButton topic="maintenance" />
      </h4>
      <dl className="stats">
        <dt>{t('common:check.c')}</dt>
        <dd>{t('used.afterDelivery', { count: terms.cCheckIntervalTurns })}</dd>
        <dt>{t('common:check.d')}</dt>
        <dd>{t('used.afterDelivery', { count: terms.dCheckIntervalTurns })}</dd>
      </dl>

      <h4>{t('order.cost')}</h4>
      <dl className="stats">
        {mode === 'lease' ? (
          <>
            <dt>{t('spec.rent')}</dt>
            <dd>{formatMoney(type.dryLeaseCentsPerMonth, locale)}</dd>
            {retrofitCents > 0 && (
              <>
                <dt>{t('order.retrofitsNow')}</dt>
                <dd>{formatMoney(retrofitCents, locale, true)}</dd>
              </>
            )}
          </>
        ) : (
          <>
            <dt>{t('spec.price')}</dt>
            <dd>{formatMoney(type.listPriceCents, locale, true)}</dd>
            {retrofitCents > 0 && (
              <>
                <dt>{t('cabin.retrofitPrice')}</dt>
                <dd>{formatMoney(retrofitCents, locale, true)}</dd>
              </>
            )}
            <dt>{t('order.deposit')}</dt>
            <dd>{formatPercentBp(terms.purchaseDepositBp, locale, 0)}</dd>
          </>
        )}
      </dl>
      {preview.isError && <ErrorNote error={preview.error} />}
      {submit.isError && <ErrorNote error={submit.error} />}
      <div className="button-row">
        <button
          type="button"
          className="primary"
          disabled={!command || submit.isPending}
          onClick={handleOrder}
        >
          {t(`order.submit.${mode}`)}
        </button>
      </div>
    </section>
  );
}
