import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CabinLayout } from '../../bindings/CabinLayout';
import type { CabinPreview } from '../../bindings/CabinPreview';
import type { Retrofits } from '../../bindings/Retrofits';
import type { RetrofitTerms } from '../../bindings/RetrofitTerms';
import { HelpButton } from '../../components/HelpButton';
import { useLocale } from '../../hooks/useLocale';
import { cabinErrorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { CabinSlider } from './CabinSlider';
import { LEGROOMS } from './cabinGeometry';
import { formatSeats } from './configLabel';
import type { CabinDraft } from './useCabinDraft';

/** Retrofits in the order the editor lists them. */
const RETROFITS: (keyof Retrofits)[] = ['efficientEngines', 'longRangeTank', 'wifi'];

/** Props of {@link CabinEditor}. */
export type CabinEditorProps = {
  /** The aircraft type. */
  type: AircraftTypeInfo;
  /** Retrofit effects from the catalogue terms. */
  terms: RetrofitTerms;
  /** The layout and retrofits being edited. */
  draft: CabinDraft;
  /** Called with a changed draft. */
  onChange: (draft: CabinDraft) => void;
  /** The core's preview of the draft, once loaded. */
  preview: CabinPreview | undefined;
  /** Retrofits the aircraft already has; they cannot be removed. */
  fitted?: Retrofits;
};

/**
 * Edits a cabin: a layout preset to start from, the economy legroom, the
 * premium cabins on a slider, and retrofits, with the core's preview of
 * seats, range, fuel burn and prices.
 */
export function CabinEditor({ type, terms, draft, onChange, preview, fitted }: CabinEditorProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const shown: CabinLayout = preview?.layout ?? draft.cabin;
  const matching = type.presets.findIndex((p) => sameRows(p.layout, shown));
  const setCabin = (cabin: CabinLayout) => onChange({ ...draft, cabin });

  return (
    <div className="cabin-editor">
      <label className="field">
        <span>{t('cabin.preset')}</span>
        <select
          value={matching}
          onChange={(event) => {
            const preset = type.presets[Number(event.target.value)];
            if (preset) {
              setCabin(preset.layout);
            }
          }}
        >
          {matching < 0 && <option value={-1}>{t('cabin.custom')}</option>}
          {type.presets.map((p, index) => {
            const isSuggested =
              p.preset.purpose === type.suggestedPreset.purpose &&
              p.preset.routeClass === type.suggestedPreset.routeClass;
            return (
              <option key={index} value={index}>
                {t('cabin.presetOption', {
                  purpose: t(`cabin.purpose.${p.preset.purpose}`),
                  class: t(`common:routeClass.${p.preset.routeClass}`),
                  seats: formatSeats(p.seats),
                })}
                {isSuggested ? ` ${t('cabin.suggested')}` : ''}
              </option>
            );
          })}
        </select>
      </label>

      <div className="field">
        <span>{t('cabin.legroom')}</span>
        <div className="segmented" role="group" aria-label={t('cabin.legroom')}>
          {LEGROOMS.map((legroom, i) => (
            <button
              key={legroom}
              type="button"
              aria-pressed={draft.cabin.legroom === legroom}
              onClick={() => setCabin({ ...draft.cabin, legroom })}
            >
              {t(`legroom.${legroom}`)} ({type.economyPitchIn[i]}″)
            </button>
          ))}
        </div>
        <span className="hint">
          {t('cabin.pitches', {
            first: type.body === 'wide' ? `${type.pitchIn[0]}″` : '–',
            business: `${type.pitchIn[1]}″`,
            premium: `${type.pitchIn[2]}″`,
          })}
        </span>
      </div>

      <CabinSlider
        type={type}
        layout={shown}
        onChange={(rows) =>
          setCabin({ ...draft.cabin, rows: [rows[0], rows[1], rows[2], draft.cabin.rows[3]] })
        }
      />

      {preview && (
        <p className={preview.problem ? 'error' : undefined}>
          {preview.problem
            ? cabinErrorMessage(preview.problem)
            : t('cabin.summary', {
                seats: formatSeats(preview.seats),
                total: preview.totalSeats,
                max: type.seatsMax,
              })}{' '}
          {preview.problem && <HelpButton topic="cabins" />}
        </p>
      )}

      <fieldset className="retrofits">
        <legend>
          {t('retrofit.title')} <HelpButton topic="cabins" />
        </legend>
        {RETROFITS.map((key) => {
          const isFitted = fitted?.[key] ?? false;
          return (
            <label key={key} className="checkbox-field">
              <input
                type="checkbox"
                checked={draft.retrofits[key] || isFitted}
                disabled={isFitted}
                onChange={(event) =>
                  onChange({
                    ...draft,
                    retrofits: { ...draft.retrofits, [key]: event.target.checked },
                  })
                }
              />
              <span>
                <strong>{t(`retrofit.${key}.name`)}</strong>{' '}
                {isFitted ? t('retrofit.fitted') : retrofitPrice(type, key, locale)}
                <br />
                <span className="hint">{retrofitEffect(key, terms, locale, t)}</span>
              </span>
            </label>
          );
        })}
      </fieldset>

      {preview && (
        <dl className="stats">
          <dt>{t('spec.range')}</dt>
          <dd>{formatCount(preview.rangeKm, locale)} km</dd>
          <dt>{t('cabin.fuelBurn')}</dt>
          <dd>{formatPercentBp(preview.fuelBurnBp, locale, 0)}</dd>
          {preview.monthlyFeeCents > 0 && (
            <>
              <dt>{t('cabin.monthlyFee')}</dt>
              <dd>{formatMoney(preview.monthlyFeeCents, locale)}</dd>
            </>
          )}
          {preview.modificationPriceCents === null ? (
            preview.retrofitPriceCents > 0 && (
              <>
                <dt>{t('cabin.retrofitPrice')}</dt>
                <dd>{formatMoney(preview.retrofitPriceCents, locale, true)}</dd>
              </>
            )
          ) : (
            <>
              <dt>{t('cabin.modificationPrice')}</dt>
              <dd>{formatMoney(preview.modificationPriceCents, locale, true)}</dd>
            </>
          )}
        </dl>
      )}
    </div>
  );
}

/** Whether two layouts have the same rows and legroom. */
function sameRows(a: CabinLayout, b: CabinLayout): boolean {
  return a.legroom === b.legroom && a.rows.every((rows, i) => rows === b.rows[i]);
}

/** The price of one retrofit on a type, when fitted before delivery. */
function retrofitPrice(type: AircraftTypeInfo, key: keyof Retrofits, locale: string): string {
  const cents = {
    efficientEngines: type.retrofitPrices.efficientEnginesCents,
    longRangeTank: type.retrofitPrices.longRangeTankCents,
    wifi: type.retrofitPrices.wifiCents,
  }[key];
  return formatMoney(cents, locale, true);
}

/** One line on what a retrofit does, from the catalogue terms. */
function retrofitEffect(
  key: keyof Retrofits,
  terms: RetrofitTerms,
  locale: string,
  t: (key: string, values: Record<string, string>) => string,
): string {
  const change = (bp: number) => formatPercentBp(Math.abs(bp - 10_000), locale, 0);
  switch (key) {
    case 'efficientEngines':
      return t('retrofit.efficientEngines.effect', {
        fuel: change(terms.efficientEnginesFuelBp),
        range: change(terms.efficientEnginesRangeBp),
      });
    case 'longRangeTank':
      return t('retrofit.longRangeTank.effect', {
        fuel: change(terms.longRangeTankFuelBp),
        range: change(terms.longRangeTankRangeBp),
      });
    case 'wifi':
      return t('retrofit.wifi.effect', {
        fee: formatMoney(terms.wifiMonthlyCents, locale),
        quality: formatPercentBp(terms.wifiQualityBp, locale, 0),
      });
  }
}
