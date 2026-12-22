import { useTranslation } from 'react-i18next';
import type { DemandSeason } from '../../bindings/DemandSeason';
import type { DiscountMode } from '../../bindings/DiscountMode';
import { HelpButton } from '../../components/HelpButton';
import { useLocale } from '../../hooks/useLocale';
import { formatDecimal, formatPercentBp } from '../../utils/format';

/** Step of the discount share sliders. Unit: basis points. */
const SHARE_STEP_BP = 500;

/** A change the editor asks for. */
export type DiscountChange =
  { kind: 'manual'; discountShareBp: number } | { kind: 'mode'; mode: DiscountMode };

/** Props of {@link DiscountEditor}. */
export type DiscountEditorProps = {
  /** The mode shown (the draft's, else the route's). */
  mode: DiscountMode;
  /** Discount share in manual mode: 10000 minus the protected share. Unit: basis points. */
  manualShareBp: number;
  /** The share the route sells next month in its saved mode. Unit: basis points. */
  currentShareBp: number;
  /** The route's demand factor next month. */
  demandFactor: number;
  /** Kind of month that makes it. */
  demandSeason: DemandSeason;
  /** Whether a change is being drafted (the current share no longer applies). */
  isDrafting: boolean;
  /** Called with the change to draft. */
  onChange: (change: DiscountChange) => void;
};

/**
 * Edits how a route picks its discount seat share: automatically from the
 * month's demand, a fixed share, or one share each for low, mid and peak
 * months. Shows the coming month's demand factor and the share it gives.
 */
export function DiscountEditor({
  mode,
  manualShareBp,
  currentShareBp,
  demandFactor,
  demandSeason,
  isDrafting,
  onChange,
}: DiscountEditorProps) {
  const { t } = useTranslation('routes');
  const locale = useLocale();
  const percent = (bp: number) => formatPercentBp(bp, locale, 0);

  const handleKind = (kind: DiscountMode['kind']) => {
    if (kind === 'manual') {
      onChange({ kind: 'manual', discountShareBp: currentShareBp });
    } else if (kind === 'auto') {
      onChange({ kind: 'mode', mode: { kind: 'auto' } });
    } else {
      onChange({
        kind: 'mode',
        mode: {
          kind: 'seasonal',
          low_bp: currentShareBp,
          mid_bp: currentShareBp,
          peak_bp: currentShareBp,
        },
      });
    }
  };

  const slider = (label: string, value: number, onValue: (bp: number) => void) => (
    <label className="field" key={label}>
      <span>
        {label}: <strong>{percent(value)}</strong>
      </span>
      <input
        type="range"
        min={0}
        max={10000}
        step={SHARE_STEP_BP}
        value={value}
        onChange={(event) => onValue(Number(event.target.value))}
      />
    </label>
  );

  return (
    <div className="field">
      <label className="field">
        <span>{t('discount.title')}</span>
        <select
          value={mode.kind}
          onChange={(event) => handleKind(event.target.value as DiscountMode['kind'])}
        >
          <option value="auto">{t('discount.mode.auto')}</option>
          <option value="manual">{t('discount.mode.manual')}</option>
          <option value="seasonal">{t('discount.mode.seasonal')}</option>
        </select>
      </label>
      <span className="hint">
        {t('discount.now', {
          factor: formatDecimal(demandFactor, locale),
          season: t(`discount.season.${demandSeason}`),
        })}
        {!isDrafting && t('discount.nowShare', { share: percent(currentShareBp) })}
      </span>
      {mode.kind === 'manual' &&
        slider(t('discount.share'), manualShareBp, (bp) =>
          onChange({ kind: 'manual', discountShareBp: bp }),
        )}
      {mode.kind === 'seasonal' &&
        (['low', 'mid', 'peak'] as const).map((season) =>
          slider(t(`discount.season.${season}`), mode[`${season}_bp`], (bp) =>
            onChange({ kind: 'mode', mode: { ...mode, [`${season}_bp`]: bp } }),
          ),
        )}
      <span className="hint">
        {t(`discount.hint.${mode.kind}`)} <HelpButton topic="discounts" />
      </span>
    </div>
  );
}
