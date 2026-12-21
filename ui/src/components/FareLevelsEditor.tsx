import { useTranslation } from 'react-i18next';
import { useLocale } from '../hooks/useLocale';
import { formatPercentBp } from '../utils/format';

/** Slider step of a fare level. Unit: basis points. */
const FARE_LEVEL_STEP_BP = 100;
/** The suggested fare level: 100 %. Unit: basis points. */
export const SUGGESTED_LEVEL_BP = 10_000;
/** Fare levels at the suggested fares, one per cabin class. */
export const SUGGESTED_LEVELS_BP: [number, number, number, number] = [
  SUGGESTED_LEVEL_BP,
  SUGGESTED_LEVEL_BP,
  SUGGESTED_LEVEL_BP,
  SUGGESTED_LEVEL_BP,
];
/** Cabin class codes in the core's order (first, business, premium economy, economy). */
const CLASS_CODES = ['F', 'J', 'W', 'Y'] as const;

/** Props of {@link FareLevelsEditor}. */
export type FareLevelsEditorProps = {
  /**
   * Fare level of each cabin class (first, business, premium economy,
   * economy): its fare in every market of the route as a share of the
   * suggested fare. Unit: basis points.
   */
  value: [number, number, number, number];
  /** Whether the route has seats in each class; a class without seats is shown disabled. */
  offered: [boolean, boolean, boolean, boolean];
  /** Lowest allowed level. Unit: basis points. */
  min: number;
  /** Highest allowed level. Unit: basis points. */
  max: number;
  /** Called with the new levels. */
  onChange: (bp: [number, number, number, number]) => void;
};

/**
 * One fare level slider per cabin class, limited to the allowed band, with
 * a reset to the suggested fares (100 %). A class the route has no seats in
 * is disabled and keeps its level.
 */
export function FareLevelsEditor({ value, offered, min, max, onChange }: FareLevelsEditorProps) {
  const { t } = useTranslation();
  const locale = useLocale();
  const isSuggested = value.every((bp, c) => !offered[c] || bp === SUGGESTED_LEVEL_BP);
  const setLevel = (c: number, bp: number) =>
    onChange(value.map((old, i) => (i === c ? bp : old)) as [number, number, number, number]);
  return (
    <div className="field fare-levels">
      <span>
        {t('fare.label')}
        {!isSuggested && (
          <button
            type="button"
            className="link-button"
            onClick={() =>
              onChange(value.map((bp, c) => (offered[c] ? SUGGESTED_LEVEL_BP : bp)) as typeof value)
            }
          >
            {t('fare.reset')}
          </button>
        )}
      </span>
      {CLASS_CODES.map((code, c) => (
        <div key={code} className={offered[c] ? 'fare-level-row' : 'fare-level-row is-disabled'}>
          <span>{t(`fleet:cabinClass.${code}`)}</span>
          <input
            type="range"
            aria-label={t('fare.classLabel', { class: t(`fleet:cabinClass.${code}`) })}
            min={min}
            max={max}
            step={FARE_LEVEL_STEP_BP}
            value={value[c]}
            disabled={!offered[c]}
            onChange={(event) => setLevel(c, Number(event.target.value))}
          />
          <strong>{formatPercentBp(value[c], locale, 0)}</strong>
          {!offered[c] && <span className="hint fare-level-note">{t('fare.noSeats')}</span>}
        </div>
      ))}
      <span className="hint">
        {t('fare.range', {
          min: formatPercentBp(min, locale, 0),
          max: formatPercentBp(max, locale, 0),
        })}{' '}
        {t('fare.hint')}
      </span>
    </div>
  );
}
