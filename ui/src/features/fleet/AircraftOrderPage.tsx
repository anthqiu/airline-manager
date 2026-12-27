import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirlineId } from '../../bindings/AirlineId';
import type { FleetTerms } from '../../bindings/FleetTerms';
import { ErrorNote } from '../../components/ErrorNote';
import { HelpButton } from '../../components/HelpButton';
import { useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { formatArrival } from '../../utils/formatArrival';
import { type AircraftOffer, type Contract, orderCommand } from './aircraftOffer';
import { CabinSection } from './CabinSection';
import { LeaseTermField } from './LeaseTermField';
import { PriceComparison } from './PriceComparison';
import { type CabinDraft, suggestedDraft, useCabinDraft } from './useCabinDraft';
import { CHECK_SOON_TURNS } from './UsedListingCard';

/** The contracts, in button order. */
const CONTRACTS: Contract[] = ['buy', 'lease'];

/** Props of {@link AircraftOrderPage}. */
export type AircraftOrderPageProps = {
  /** The new or used aircraft. */
  offer: AircraftOffer;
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
 * The page of one aircraft on offer, new or used: its data and first checks
 * on the left, the contract (buy or lease), the cabin, the cost and the order
 * button on the right.
 */
export function AircraftOrderPage({
  offer,
  terms,
  airline,
  initialCabin,
  onBack,
  onOrdered,
}: AircraftOrderPageProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const [contract, setContract] = useState<Contract>('buy');
  const [termTurns, setTermTurns] = useState(terms.dryLeaseMinTermTurns);
  const { type, listing } = offer;
  const { draft, setDraft, preview, layout } = useCabinDraft(
    type,
    initialCabin ?? suggestedDraft(type),
  );
  const retrofitCents = preview.data?.retrofitPriceCents ?? 0;
  const delivery = offer.delivery[contract];
  const checks = [
    {
      kind: 'c',
      turns: offer.cCheckInTurns,
      date: delivery.dates.cCheck,
      downtimeTurns: terms.cCheckDowntimeTurns,
      costCents: type.cCheckCostCents,
    },
    {
      kind: 'd',
      turns: offer.dCheckInTurns,
      date: delivery.dates.dCheck,
      downtimeTurns: terms.dCheckDowntimeTurns,
      costCents: type.dCheckCostCents,
    },
  ].sort((a, b) => a.turns - b.turns);

  const handleOrder = () => {
    if (!layout) {
      return;
    }
    const command = orderCommand(offer, airline, {
      contract,
      termTurns,
      cabin: layout,
      retrofits: draft.retrofits,
    });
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
          ← {t('market.back')}
        </button>
      </div>
      <div className="acquire-layout">
        <section className="market-facts">
          <h3>
            {type.name} <span className="hint">{type.typeCode}</span>
          </h3>
          <dl className="stats">
            <dt>{t('columns.age')}</dt>
            <dd>
              {listing
                ? t('market.age', {
                    years: Math.floor(listing.ageMonths / 12),
                    months: listing.ageMonths % 12,
                  })
                : t('ageNew')}
            </dd>
            <dt>{t('market.price')}</dt>
            <dd>
              {formatMoney(offer.priceCents, locale)}
              {listing && (
                <>
                  <br />
                  <PriceComparison differenceBp={listing.priceDifferenceBp} />
                </>
              )}
            </dd>
            <dt>{t('spec.rent')}</dt>
            <dd>{formatMoney(offer.rentCentsPerMonth, locale)}</dd>
            <dt>{t('spec.seats')}</dt>
            <dd>{t('market.seatsUpTo', { seats: formatCount(type.seatsMax, locale) })}</dd>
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
            {t('market.firstChecks')} <HelpButton topic="maintenance" />
          </h4>
          {checks.map((check) => (
            <div key={check.kind} className="market-check">
              <strong>
                {t(`common:check.${check.kind}`)} · {t('common:shortDate', check.date)}
              </strong>
              <span className={check.turns <= CHECK_SOON_TURNS ? 'market-check-soon' : 'muted'}>
                {t('market.afterDelivery', { count: check.turns })}
              </span>
              <dl className="stats">
                <dt>{t('market.downtime')}</dt>
                <dd>{t('months', { count: check.downtimeTurns })}</dd>
                <dt>{t('market.checkCost')}</dt>
                <dd>{formatMoney(check.costCents, locale)}</dd>
              </dl>
            </div>
          ))}
          {listing && <p className="hint">{t('market.turnsLeft', { count: listing.turnsLeft })}</p>}
        </section>

        <section className="order-panel">
          <h4>{t('market.contract.label')}</h4>
          <div className="segmented" role="group" aria-label={t('market.contract.label')}>
            {CONTRACTS.map((option) => (
              <button
                key={option}
                type="button"
                aria-pressed={contract === option}
                onClick={() => setContract(option)}
              >
                {t(`market.contract.${option}`)}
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
            <dt>{t(contract === 'buy' ? 'market.price' : 'spec.rent')}</dt>
            <dd>
              {formatMoney(contract === 'buy' ? offer.priceCents : offer.rentCentsPerMonth, locale)}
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
            <dt>{t('market.delivery')}</dt>
            <dd>
              {formatArrival(delivery.turns, t)} · {t('common:shortDate', delivery.dates.delivery)}
            </dd>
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
              {t(`market.contract.${contract}`)}
            </button>
          </div>
        </section>
      </div>
    </>
  );
}
