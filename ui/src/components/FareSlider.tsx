import { useTranslation } from 'react-i18next';
import { useLocale } from '../hooks/useLocale';
import { formatMoney } from '../utils/format';

/** Slider step for fares. Unit: cents. */
const FARE_STEP_CENTS = 100;

/** Props of {@link FareSlider}. */
export type FareSliderProps = {
  /** Base fare. Unit: cents. */
  value: number;
  /** Lowest allowed base fare. Unit: cents. */
  min: number;
  /** Highest allowed base fare. Unit: cents. */
  max: number;
  /** The core's suggested base fare. Unit: cents. */
  suggested: number;
  /** Called with the new fare. */
  onChange: (cents: number) => void;
};

/** A base-fare slider limited to the allowed band, with a reset to the suggested fare. */
export function FareSlider({ value, min, max, suggested, onChange }: FareSliderProps) {
  const { t } = useTranslation();
  const locale = useLocale();
  return (
    <div className="field">
      <span>
        {t('fare.label')}: <strong>{formatMoney(value, locale)}</strong>
        {value !== suggested && (
          <button type="button" className="link-button" onClick={() => onChange(suggested)}>
            {t('fare.reset', { fare: formatMoney(suggested, locale) })}
          </button>
        )}
      </span>
      <input
        type="range"
        aria-label={t('fare.label')}
        min={min}
        max={max}
        step={FARE_STEP_CENTS}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <span className="range-ends hint">
        <span>{formatMoney(min, locale)}</span>
        <span>{formatMoney(max, locale)}</span>
      </span>
    </div>
  );
}
