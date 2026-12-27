import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { AirlineId } from '../../bindings/AirlineId';
import type { Command } from '../../bindings/Command';
import type { FleetTerms } from '../../bindings/FleetTerms';
import type { UsedListingView } from '../../bindings/UsedListingView';
import { ErrorNote } from '../../components/ErrorNote';
import { HelpButton } from '../../components/HelpButton';
import { useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { CabinSection } from './CabinSection';
import { LeaseTermField } from './LeaseTermField';
import { PriceComparison } from './PriceComparison';
import { type CabinDraft, suggestedDraft, useCabinDraft } from './useCabinDraft';
import { CHECK_SOON_TURNS } from './UsedListingCard';

/** Ways to take a used aircraft. */
const CONTRACTS = ['buy', 'lease'] as const;

/** Props of {@link UsedOrderPanel}. */
export type UsedOrderPanelProps = {
  /** The aircraft on offer. */
  listing: UsedListingView;
  /** Its type. */
  type: AircraftTypeInfo;
  /** Contract terms from the catalogue. */
  terms: FleetTerms;
  /** The player's airline. */
  airline: AirlineId;
  /** Cabin to start from; omit for the suggested one. */
  initialCabin?: CabinDraft;
  /** Returns to the search results. */
  onBack: () => void;
  /** Called with the cabin once the order is queued. */
  onOrdered: (cabin: CabinDraft) => void;
};

/**
 * The page of one used aircraft: its data and first checks on the left, the
 * contract (buy or lease), the cabin, the cost and the order button on the
 * right.
 */
export function UsedOrderPanel({
  listing,
  type,
  terms,
  airline,
  initialCabin,
  onBack,
  onOrdered,
}: UsedOrderPanelProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const [contract, setContract] = useState<(typeof CONTRACTS)[number]>('buy');
  const [termTurns, setTermTurns] = useState(terms.dryLeaseMinTermTurns);
  const { draft, setDraft, preview, layout } = useCabinDraft(
    type,
    initialCabin ?? suggestedDraft(type),
  );
  const retrofitCents = preview.data?.retrofitPriceCents ?? 0;
  const dates = contract === 'buy' ? listing.bought : listing.leased;
  const checks = [
    {
      kind: 'c',
      turns: listing.cCheckInTurns,
      date: dates.cCheck,
      downtimeTurns: terms.cCheckDowntimeTurns,
      costCents: listing.cCheckCostCents,
    },
    {
      kind: 'd',
      turns: listing.dCheckInTurns,
      date: dates.dCheck,
      downtimeTurns: terms.dCheckDowntimeTurns,
      costCents: listing.dCheckCostCents,
    },
  ].sort((a, b) => a.turns - b.turns);

  const handleOrder = () => {
    if (!layout) {
      return;
    }
    const order = { airline, listing: listing.id, cabin: layout, retrofits: draft.retrofits };
    const command: Command =
      contract === 'buy'
        ? { type: 'buy_used_aircraft', ...order }
        : { type: 'lease_used_aircraft', ...order, term_turns: termTurns };
    submit.mutate(command, {
      onSuccess: () => {
        useUiStore
          .getState()
          .showNotice(t(contract === 'buy' ? 'buyQueued' : 'leaseQueued', { type: type.typeCode }));
        onOrdered(draft);
      },
    });
  };

  return (
    <>
      <div className="button-row">
        <button type="button" onClick={onBack}>
          ← {t('used.back')}
        </button>
      </div>
      <div className="acquire-layout">
        <section className="used-facts">
          <h3>
            {type.name} <span className="hint">{type.typeCode}</span>
          </h3>
          <dl className="stats">
            <dt>{t('columns.age')}</dt>
            <dd>
              {t('used.age', {
                years: Math.floor(listing.ageMonths / 12),
                months: listing.ageMonths % 12,
              })}
            </dd>
            <dt>{t('used.price')}</dt>
            <dd>
              {formatMoney(listing.priceCents, locale)}
              <br />
              <PriceComparison differenceBp={listing.priceDifferenceBp} />
            </dd>
            <dt>{t('spec.rent')}</dt>
            <dd>{formatMoney(listing.rentCentsPerMonth, locale)}</dd>
            <dt>{t('spec.range')}</dt>
            <dd>{formatCount(type.rangeKm, locale)} km</dd>
            <dt>{t('spec.speed')}</dt>
            <dd>{formatCount(type.cruiseKmh, locale)} km/h</dd>
            <dt>{t('spec.turnaround')}</dt>
            <dd>{t('minutes', { count: type.minTurnaroundMinutes })}</dd>
            <dt>{t('spec.cabinClasses')}</dt>
            <dd>{t(`body.${type.body}`)}</dd>
          </dl>
          <h4>
            {t('used.firstChecks')} <HelpButton topic="maintenance" />
          </h4>
          {checks.map((check) => (
            <div key={check.kind} className="used-check">
              <strong>
                {t(`common:check.${check.kind}`)} · {t('common:shortDate', check.date)}
              </strong>
              <span className={check.turns <= CHECK_SOON_TURNS ? 'used-check-soon' : 'muted'}>
                {t('used.afterDelivery', { count: check.turns })}
              </span>
              <dl className="stats">
                <dt>{t('used.downtime')}</dt>
                <dd>{t('months', { count: check.downtimeTurns })}</dd>
                <dt>{t('used.checkCost')}</dt>
                <dd>{formatMoney(check.costCents, locale)}</dd>
              </dl>
            </div>
          ))}
          <p className="hint">{t('used.turnsLeft', { count: listing.turnsLeft })}</p>
        </section>

        <section className="order-panel">
          <h4>{t('used.contract.label')}</h4>
          <div className="segmented" role="group" aria-label={t('used.contract.label')}>
            {CONTRACTS.map((option) => (
              <button
                key={option}
                type="button"
                aria-pressed={contract === option}
                onClick={() => setContract(option)}
              >
                {t(`used.contract.${option}`)}
              </button>
            ))}
          </div>
          {contract === 'lease' && (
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

          <h4>{t('order.cost')}</h4>
          <dl className="stats">
            <dt>{t(contract === 'buy' ? 'used.price' : 'spec.rent')}</dt>
            <dd>
              {formatMoney(
                contract === 'buy' ? listing.priceCents : listing.rentCentsPerMonth,
                locale,
              )}
            </dd>
            {retrofitCents > 0 && (
              <>
                <dt>{t(contract === 'buy' ? 'cabin.retrofitPrice' : 'order.retrofitsNow')}</dt>
                <dd>{formatMoney(retrofitCents, locale)}</dd>
              </>
            )}
            {contract === 'buy' && (
              <>
                <dt>{t('order.deposit')}</dt>
                <dd>{formatPercentBp(terms.purchaseDepositBp, locale, 0)}</dd>
              </>
            )}
            <dt>{t('used.delivery')}</dt>
            <dd>{t('common:shortDate', dates.delivery)}</dd>
          </dl>
          {preview.isError && <ErrorNote error={preview.error} />}
          {submit.isError && <ErrorNote error={submit.error} />}
          <div className="button-row">
            <button
              type="button"
              className="primary"
              disabled={!layout || submit.isPending}
              onClick={handleOrder}
            >
              {t(`used.contract.${contract}`)}
            </button>
          </div>
        </section>
      </div>
    </>
  );
}
