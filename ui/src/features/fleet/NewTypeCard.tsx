import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatMoney } from '../../utils/format';

/** Props of {@link NewTypeCard}. */
export type NewTypeCardProps = {
  /** The aircraft type. */
  type: AircraftTypeInfo;
  /** Opens the type. */
  onOpen: () => void;
};

/**
 * One type of the new aircraft: its size and range, its cabin, and its price
 * and rent. A click anywhere opens it.
 */
export function NewTypeCard({ type, onOpen }: NewTypeCardProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const seats = type.presets.map((preset) => preset.totalSeats);
  return (
    <li>
      <button type="button" className="market-card" onClick={onOpen}>
        <span className="market-card-main">
          <strong>
            {type.name} <span className="hint">{type.typeCode}</span>
          </strong>
          <span>
            <span className="muted">{t('spec.range')}</span> {formatCount(type.rangeKm, locale)} km
          </span>
          <span className="hint">
            {t('market.seatsUpTo', { seats: formatCount(type.seatsMax, locale) })}
          </span>
        </span>
        <span className="market-card-details">
          <span>
            <span className="muted">{t('market.usualSeats')}</span> {Math.min(...seats)}–
            {Math.max(...seats)}
          </span>
          <span>
            <span className="muted">{t('spec.speed')}</span> {formatCount(type.cruiseKmh, locale)}{' '}
            km/h
          </span>
          <span className="hint">{t(`body.${type.body}`)}</span>
        </span>
        <span className="market-card-price">
          <strong>{formatMoney(type.listPriceCents, locale, true)}</strong>
          <span>
            {t('market.perMonth', { rent: formatMoney(type.dryLeaseCentsPerMonth, locale) })}
          </span>
        </span>
      </button>
    </li>
  );
}
