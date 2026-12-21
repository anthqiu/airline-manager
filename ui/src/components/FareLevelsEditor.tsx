import { useTranslation } from 'react-i18next';
import { useLocale } from '../hooks/useLocale';
import { formatPercentBp } from '../utils/format';

/** Slider step of the fare level. Unit: basis points. */
const FARE_LEVEL_STEP_BP = 100;
/** The suggested fare level: 100 %. Unit: basis points. */
const SUGGESTED_LEVEL_BP = 10_000;

/** Props of {@link FareLevelSlider}. */
export type FareLevelSliderProps = {
  /** Fare level: the base fare of every market of the route as a share of its suggested fare. Unit: basis points. */
  value: number;
  /** Lowest allowed level. Unit: basis points. */
  min: number;
  /** Highest allowed level. Unit: basis points. */
  max: number;
  /** Called with the new level. */
  onChange: (bp: number) => void;
};

/**
 * A fare level slider limited to the allowed band, with a reset to the
 * suggested fares (100 %). One level sets the fares of all the markets of a
 * route, each relative to its own suggested fare.
 */
export function FareLevelSlider({ value, min, max, onChange }: FareLevelSliderProps) {
  const { t } = useTranslation();
  const locale = useLocale();
  return (
    <div className="field">
      <span>
        {t('fare.label')}: <strong>{formatPercentBp(value, locale, 0)}</strong>
        {value !== SUGGESTED_LEVEL_BP && (
          <button
            type="button"
            className="link-button"
            onClick={() => onChange(SUGGESTED_LEVEL_BP)}
          >
            {t('fare.reset')}
          </button>
        )}
      </span>
      <input
        type="range"
        aria-label={t('fare.label')}
        min={min}
        max={max}
        step={FARE_LEVEL_STEP_BP}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <span className="range-ends hint">
        <span>{formatPercentBp(min, locale, 0)}</span>
        <span>{formatPercentBp(max, locale, 0)}</span>
      </span>
      <span className="hint">{t('fare.hint')}</span>
    </div>
  );
}
