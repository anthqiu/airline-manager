import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { AirlineId } from '../../bindings/AirlineId';
import type { Command } from '../../bindings/Command';
import type { FleetTerms } from '../../bindings/FleetTerms';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { useFleetConfigs, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { type AcquireMode, offeredAges } from './acquireMode';
import { CabinEditor } from './CabinEditor';
import { configKey, configLabel } from './configLabel';
import { suggestedDraft, useCabinDraft } from './useCabinDraft';

/** Props of {@link OrderPanel}. */
export type OrderPanelProps = {
  /** The subpage: new, used or lease. */
  mode: AcquireMode;
  /** The aircraft type. */
  type: AircraftTypeInfo;
  /** Contract terms from the catalogue. */
  terms: FleetTerms;
  /** The player's airline. */
  airline: AirlineId;
};

/**
 * The order of one type: age (used aircraft and leases), lease term, the
 * cabin and retrofits, the price, and the order button.
 */
export function OrderPanel({ mode, type, terms, airline }: OrderPanelProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const ages = offeredAges(type, mode);
  const [ageYears, setAgeYears] = useState(ages[0] ?? 0);
  const [termTurns, setTermTurns] = useState(terms.dryLeaseMinTermTurns);
  const { draft, setDraft, preview, layout } = useCabinDraft(type, suggestedDraft(type));
  // Configurations of this type already in the fleet, to order more of the same.
  const fleetConfigs = (useFleetConfigs().data ?? []).filter(
    (c) => c.config.config.aircraftType === type.id,
  );
  const used = type.usedOffers.find((offer) => offer.ageYears === ageYears);
  const price = ageYears > 0 && used ? used.priceCents : type.listPriceCents;
  const rent = ageYears > 0 && used ? used.dryLeaseCentsPerMonth : type.dryLeaseCentsPerMonth;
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
            age_years: ageYears,
            cabin: layout,
            retrofits: draft.retrofits,
          }
        : {
            type: 'buy_aircraft',
            airline,
            aircraft_type: type.id,
            age_years: ageYears,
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

      {mode !== 'new' && (
        <label className="field">
          <span>{t('age')}</span>
          <select value={ageYears} onChange={(event) => setAgeYears(Number(event.target.value))}>
            {ages.map((age) => (
              <option key={age} value={age}>
                {age === 0 ? t('ageNew') : t('ageYears', { years: age })}
              </option>
            ))}
          </select>
        </label>
      )}
      {mode === 'lease' && (
        <label className="field">
          <span>{t('termTurns')}</span>
          <input
            type="number"
            min={terms.dryLeaseMinTermTurns}
            step={12}
            value={termTurns}
            onChange={(event) =>
              setTermTurns(Math.max(terms.dryLeaseMinTermTurns, Number(event.target.value) || 0))
            }
          />
        </label>
      )}

      <h4>
        {t('cabin.title')} <HelpButton topic="cabins" />
      </h4>
      {fleetConfigs.length > 0 && (
        <label className="field">
          <span>{t('order.startFrom')}</span>
          <select
            value=""
            onChange={(event) => {
              const picked = fleetConfigs.find((c) => configKey(c.config) === event.target.value);
              setDraft(
                picked
                  ? { cabin: picked.config.config.cabin, retrofits: picked.config.config.retrofits }
                  : suggestedDraft(type),
              );
            }}
          >
            <option value="" disabled>
              {t('order.startPick')}
            </option>
            <option value="suggested">{t('order.startSuggested')}</option>
            {fleetConfigs.map((c) => (
              <option key={configKey(c.config)} value={configKey(c.config)}>
                {t('order.startConfig', { config: configLabel(c.config, t) })}
              </option>
            ))}
          </select>
        </label>
      )}
      <CabinEditor
        type={type}
        terms={terms.retrofits}
        draft={draft}
        onChange={setDraft}
        preview={preview.data}
      />

      <h4>{t('order.cost')}</h4>
      <dl className="stats">
        {mode === 'lease' ? (
          <>
            <dt>{t('spec.rent')}</dt>
            <dd>{formatMoney(rent, locale)}</dd>
            {retrofitCents > 0 && (
              <>
                <dt>{t('order.retrofitsNow')}</dt>
                <dd>{formatMoney(retrofitCents, locale, true)}</dd>
              </>
            )}
          </>
        ) : (
          <>
            <dt>{t(mode === 'new' ? 'spec.price' : 'spec.usedPrice')}</dt>
            <dd>{formatMoney(price, locale, true)}</dd>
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
