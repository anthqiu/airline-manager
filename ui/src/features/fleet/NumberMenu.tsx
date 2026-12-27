import { useTranslation } from 'react-i18next';

/** Props of {@link NumberMenu}. */
export type NumberMenuProps = {
  /** Text above the menu. */
  label: string;
  /** The chosen number; `null` for any. */
  value: number | null;
  /** Numbers to choose from. */
  choices: number[];
  /** Text of a choice. */
  format: (value: number) => string;
  /** Called with the new choice; `null` for any. */
  onChange: (value: number | null) => void;
};

/** A filter drop-down of numbers with "any" on top. */
export function NumberMenu({ label, value, choices, format, onChange }: NumberMenuProps) {
  const { t } = useTranslation('fleet');
  return (
    <label className="field">
      <span>{label}</span>
      <select
        value={value ?? ''}
        onChange={(event) =>
          onChange(event.target.value === '' ? null : Number(event.target.value))
        }
      >
        <option value="">{t('market.filters.any')}</option>
        {choices.map((choice) => (
          <option key={choice} value={choice}>
            {format(choice)}
          </option>
        ))}
      </select>
    </label>
  );
}
