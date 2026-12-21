import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CabinLayout } from '../../bindings/CabinLayout';
import { CABIN_CODES } from './configLabel';
import { type PremiumRows, cabinPitches, moveBoundary, premiumClasses } from './cabinGeometry';

/** Props of {@link CabinSlider}. */
export type CabinSliderProps = {
  /** The aircraft type. */
  type: AircraftTypeInfo;
  /** The layout; its economy rows are drawn as the rest of the cabin. */
  layout: CabinLayout;
  /** Called with new first, business and premium economy rows. */
  onChange: (rows: PremiumRows) => void;
};

/**
 * A track the length of the cabin with one thumb at the end of each premium
 * cabin. Dragging a thumb sets that cabin's rows; economy takes the rest.
 * Row steppers below reach every layout, also when thumbs sit on top of
 * each other.
 */
export function CabinSlider({ type, layout, onChange }: CabinSliderProps) {
  const { t } = useTranslation('fleet');
  const pitches = cabinPitches(type, layout.legroom);
  const length = type.seatingLengthIn;
  const classes = premiumClasses(type);
  const rows: PremiumRows = [layout.rows[0], layout.rows[1], layout.rows[2]];
  // Cumulative ends of the four cabins along the track, in inches.
  const ends: number[] = [];
  let at = 0;
  for (let i = 0; i < 4; i++) {
    at += layout.rows[i] * pitches[i];
    ends.push(at);
  }
  const percent = (inches: number) => `${(100 * Math.min(inches, length)) / length}%`;

  return (
    <div className="cabin-slider">
      <div className="cabin-track" aria-hidden="true">
        {[0, 1, 2, 3].map((i) => {
          const start = i === 0 ? 0 : ends[i - 1];
          const width = ends[i] - start;
          return width > 0 ? (
            <div
              key={i}
              className={`cabin-zone cabin-zone-${CABIN_CODES[i].toLowerCase()}`}
              style={{ left: percent(start), width: percent(width) }}
              title={t(`cabinClass.${CABIN_CODES[i]}`)}
            >
              {CABIN_CODES[i]}
            </div>
          ) : null;
        })}
        {classes.map((i) => (
          <input
            key={i}
            type="range"
            className="cabin-thumb"
            aria-label={t('cabin.endOf', { class: t(`cabinClass.${CABIN_CODES[i]}`) })}
            min={0}
            max={length}
            step={1}
            value={ends[i]}
            onChange={(event) =>
              onChange(moveBoundary(type, layout.legroom, rows, i, Number(event.target.value)))
            }
          />
        ))}
      </div>
      <div className="cabin-rows">
        {classes.map((i) => (
          <label key={i} className="inline-field">
            {t('cabin.rows', { class: t(`cabinClass.${CABIN_CODES[i]}`) })}
            <input
              type="number"
              min={0}
              value={rows[i]}
              onChange={(event) => {
                const next: PremiumRows = [...rows];
                next[i] = Math.max(0, Math.floor(Number(event.target.value) || 0));
                onChange(next);
              }}
            />
          </label>
        ))}
        <span className="hint">{t('cabin.economyRows', { rows: layout.rows[3] })}</span>
      </div>
    </div>
  );
}
