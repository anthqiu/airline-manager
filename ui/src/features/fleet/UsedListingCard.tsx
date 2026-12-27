import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { UsedListingView } from '../../bindings/UsedListingView';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatMoney } from '../../utils/format';
import { PriceComparison } from './PriceComparison';

/** A first check this many months after delivery or sooner is highlighted. */
export const CHECK_SOON_TURNS = 6;

/** Props of {@link UsedListingCard}. */
export type UsedListingCardProps = {
  /** The aircraft on offer. */
  listing: UsedListingView;
  /** Its type. */
  type: AircraftTypeInfo;
  /** Opens the aircraft. */
  onOpen: () => void;
};

/**
 * One search result of the used market: the aircraft, its first checks, and
 * its price and rent. A click anywhere opens it.
 */
export function UsedListingCard({ listing, type, onOpen }: UsedListingCardProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const checks = [
    { kind: 'c', turns: listing.cCheckInTurns },
    { kind: 'd', turns: listing.dCheckInTurns },
  ];
  return (
    <li>
      <button type="button" className="market-card" onClick={onOpen}>
        <span className="market-card-main">
          <strong>
            {type.name} <span className="hint">{type.typeCode}</span>
          </strong>
          <span>
            <span className="muted">{t('columns.age')}</span>{' '}
            {t('market.age', {
              years: Math.floor(listing.ageMonths / 12),
              months: listing.ageMonths % 12,
            })}
          </span>
          <span className="hint">
            {t('market.seatsUpTo', { seats: formatCount(type.seatsMax, locale) })} ·{' '}
            {formatCount(type.rangeKm, locale)} km
          </span>
        </span>
        <span className="market-card-details">
          {checks.map(({ kind, turns }) => (
            <span key={kind}>
              <span className="muted">{t(`common:check.${kind}`)}</span>{' '}
              <span className={turns <= CHECK_SOON_TURNS ? 'market-check-soon' : ''}>
                {t('market.afterDelivery', { count: turns })}
              </span>
            </span>
          ))}
          <span className="hint">{t('market.turnsLeft', { count: listing.turnsLeft })}</span>
        </span>
        <span className="market-card-price">
          <strong>{formatMoney(listing.priceCents, locale, true)}</strong>
          <span>
            {t('market.perMonth', { rent: formatMoney(listing.rentCentsPerMonth, locale) })}
          </span>
          <PriceComparison differenceBp={listing.priceDifferenceBp} />
        </span>
      </button>
    </li>
  );
}
