import { useState } from 'react';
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

/** Props of {@link AcquireAircraftDialog}. */
export type AcquireAircraftDialogProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** Closes the dialog. */
  onClose: () => void;
};

/** Lists the aircraft types with their lease and purchase terms. */
export function AcquireAircraftDialog({ overview, onClose }: AcquireAircraftDialogProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const catalog = useCatalog();
  const submit = useSubmitCommand();

  return (
    <Dialog title={t('acquire')} onClose={onClose} isWide>
      {catalog.isError && <p className="error">{errorMessage(catalog.error)}</p>}
      {catalog.data && (
        <>
          <p className="hint">
            {t('terms', {
              leaseDelivery: catalog.data.terms.dryLeaseDeliveryTurns,
              minTerm: catalog.data.terms.dryLeaseMinTermTurns,
              buyDelivery: catalog.data.terms.purchaseDeliveryTurns,
              deposit: formatPercentBp(catalog.data.terms.purchaseDepositBp, locale, 0),
            })}
          </p>
          <div className="type-cards">
            {catalog.data.aircraftTypes.map((type) => (
              <TypeCard
                key={type.id}
                type={type}
                terms={catalog.data.terms}
                isBusy={submit.isPending}
                onLease={(termTurns) =>
                  submit.mutate(
                    {
                      type: 'lease_aircraft',
                      airline: overview.airline,
                      aircraft_type: type.id,
                      term_turns: termTurns,
                    },
                    { onSuccess: () => notify(t('leaseQueued', { type: type.typeCode })) },
                  )
                }
                onBuy={() =>
                  submit.mutate(
                    { type: 'buy_aircraft', airline: overview.airline, aircraft_type: type.id },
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
  terms: FleetTerms;
  isBusy: boolean;
  onLease: (termTurns: number) => void;
  onBuy: () => void;
};

/** One aircraft type with its specifications and order buttons. */
function TypeCard({ type, terms, isBusy, onLease, onBuy }: TypeCardProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const [termTurns, setTermTurns] = useState(terms.dryLeaseMinTermTurns);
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
        <dd>{formatMoney(type.dryLeaseCentsPerMonth, locale)}</dd>
        <dt>{t('spec.price')}</dt>
        <dd>{formatMoney(type.listPriceCents, locale, true)}</dd>
      </dl>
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
        <button type="button" disabled={isBusy} onClick={() => onLease(termTurns)}>
          {t('lease')}
        </button>
        <button type="button" disabled={isBusy} onClick={onBuy}>
          {t('buy', { deposit: formatMoney(type.purchaseDepositCents, locale, true) })}
        </button>
      </div>
    </article>
  );
}
