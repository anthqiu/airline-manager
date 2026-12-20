import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { FleetTerms } from '../../bindings/FleetTerms';
import { Dialog } from '../../components/Dialog';
import { useCatalog, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';

/** Which market the dialog shows. */
type Market = 'new' | 'used';

/** Props of {@link AcquireAircraftDialog}. */
export type AcquireAircraftDialogProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** Closes the dialog. */
  onClose: () => void;
};

/**
 * Lists aircraft to lease or buy: new aircraft of the types still in
 * production, or used aircraft of a chosen age with the core's prices.
 */
export function AcquireAircraftDialog({ overview, onClose }: AcquireAircraftDialogProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const catalog = useCatalog();
  const submit = useSubmitCommand();
  const [market, setMarket] = useState<Market>('new');
  const types = useMemo(
    () =>
      (catalog.data?.aircraftTypes ?? [])
        .filter((type) => (market === 'new' ? type.inProduction : type.usedOffers.length > 0))
        .sort((a, b) => a.seats - b.seats || a.id - b.id),
    [catalog.data, market],
  );

  return (
    <Dialog title={t('acquire')} onClose={onClose} isWide>
      {catalog.isError && <p className="error">{errorMessage(catalog.error)}</p>}
      {catalog.data && (
        <>
          <div className="segmented" role="group" aria-label={t('market.label')}>
            {(['new', 'used'] as const).map((option) => (
              <button
                key={option}
                type="button"
                aria-pressed={market === option}
                onClick={() => setMarket(option)}
              >
                {t(`market.${option}`)}
              </button>
            ))}
          </div>
          <p className="hint">
            {t(market === 'new' ? 'terms' : 'usedTerms', {
              leaseDelivery: catalog.data.terms.dryLeaseDeliveryTurns,
              minTerm: catalog.data.terms.dryLeaseMinTermTurns,
              buyDelivery: catalog.data.terms.purchaseDeliveryTurns,
              count: catalog.data.terms.usedDeliveryTurns,
              deposit: formatPercentBp(catalog.data.terms.purchaseDepositBp, locale, 0),
            })}
          </p>
          <div className="type-cards">
            {types.map((type) => (
              <TypeCard
                key={`${market}-${type.id}`}
                type={type}
                market={market}
                terms={catalog.data.terms}
                isBusy={submit.isPending}
                onLease={(termTurns, ageYears) =>
                  submit.mutate(
                    {
                      type: 'lease_aircraft',
                      airline: overview.airline,
                      aircraft_type: type.id,
                      term_turns: termTurns,
                      age_years: ageYears,
                    },
                    { onSuccess: () => notify(t('leaseQueued', { type: type.typeCode })) },
                  )
                }
                onBuy={(ageYears) =>
                  submit.mutate(
                    {
                      type: 'buy_aircraft',
                      airline: overview.airline,
                      aircraft_type: type.id,
                      age_years: ageYears,
                    },
                    { onSuccess: () => notify(t('buyQueued', { type: type.typeCode })) },
                  )
                }
              />
            ))}
          </div>
          {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}
        </>
      )}
    </Dialog>
  );
}

/** Shows a toast after a successful order. */
function notify(message: string) {
  useUiStore.getState().showNotice(message);
}

/** Props of {@link TypeCard}. */
type TypeCardProps = {
  type: AircraftTypeInfo;
  market: Market;
  terms: FleetTerms;
  isBusy: boolean;
  /** Lease for a term; age 0 is new. */
  onLease: (termTurns: number, ageYears: number) => void;
  /** Buy; age 0 is new. */
  onBuy: (ageYears: number) => void;
};

/** One aircraft type with its specifications, prices and order buttons. */
function TypeCard({ type, market, terms, isBusy, onLease, onBuy }: TypeCardProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const [termTurns, setTermTurns] = useState(terms.dryLeaseMinTermTurns);
  const [ageYears, setAgeYears] = useState(type.usedOffers[0]?.ageYears ?? 0);
  const used = type.usedOffers.find((offer) => offer.ageYears === ageYears);
  const offer =
    market === 'new' || !used
      ? {
          age: 0,
          rent: type.dryLeaseCentsPerMonth,
          price: type.listPriceCents,
          deposit: type.purchaseDepositCents,
        }
      : {
          age: used.ageYears,
          rent: used.dryLeaseCentsPerMonth,
          price: used.priceCents,
          deposit: used.depositCents,
        };
  return (
    <article className="type-card">
      <h3>
        {type.typeCode} <span className="hint">{type.name}</span>
      </h3>
      <dl className="stats">
        <dt>{t('spec.seats')}</dt>
        <dd>{type.seats}</dd>
        <dt>{t('spec.range')}</dt>
        <dd>{formatCount(type.rangeKm, locale)} km</dd>
        <dt>{t('spec.speed')}</dt>
        <dd>{formatCount(type.cruiseKmh, locale)} km/h</dd>
        <dt>{t('spec.turnaround')}</dt>
        <dd>{t('minutes', { count: type.minTurnaroundMinutes })}</dd>
        <dt>{t('spec.family')}</dt>
        <dd>{type.family}</dd>
        <dt>{t('spec.rent')}</dt>
        <dd>{formatMoney(offer.rent, locale)}</dd>
        <dt>{t(market === 'new' ? 'spec.price' : 'spec.usedPrice')}</dt>
        <dd>{formatMoney(offer.price, locale, true)}</dd>
      </dl>
      {market === 'used' && (
        <label className="inline-field">
          {t('age')}
          <select value={ageYears} onChange={(event) => setAgeYears(Number(event.target.value))}>
            {type.usedOffers.map((o) => (
              <option key={o.ageYears} value={o.ageYears}>
                {t('ageYears', { years: o.ageYears })}
              </option>
            ))}
          </select>
        </label>
      )}
      <div className="button-row">
        <label className="inline-field">
          {t('termTurns')}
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
        <button type="button" disabled={isBusy} onClick={() => onLease(termTurns, offer.age)}>
          {t('lease')}
        </button>
        <button type="button" disabled={isBusy} onClick={() => onBuy(offer.age)}>
          {t('buy', { deposit: formatMoney(offer.deposit, locale, true) })}
        </button>
      </div>
    </article>
  );
}
