import { useTranslation } from 'react-i18next';

/** Props of {@link LeaseTermField}. */
export type LeaseTermFieldProps = {
  /** The term in turns. */
  value: number;
  /** Shortest term allowed, in turns. */
  min: number;
  /** Called with a changed term, never below `min`. */
  onChange: (termTurns: number) => void;
};

/** Number field for the length of a lease. */
export function LeaseTermField({ value, min, onChange }: LeaseTermFieldProps) {
  const { t } = useTranslation('fleet');
  return (
    <label className="field">
      <span>{t('termTurns')}</span>
      <input
        type="number"
        min={min}
        step={12}
        value={value}
        onChange={(event) => onChange(Math.max(min, Number(event.target.value) || 0))}
      />
    </label>
  );
}
