import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { parseLimit } from './parseLimit';

/** Props of {@link MoneyLimit}. */
export type MoneyLimitProps = {
  /** Text above the field; names the unit. */
  label: string;
  /** The limit the field starts with; `null` for none. */
  cents: number | null;
  /** Cents in one of the units the player types. */
  centsPerUnit: number;
  /** Called with the new limit; `null` for none. */
  onChange: (cents: number | null) => void;
};

/**
 * A filter field for the most the player wants to pay; empty for no limit.
 *
 * @remarks Keeps its own text, so give it a new `key` to clear it.
 */
export function MoneyLimit({ label, cents, centsPerUnit, onChange }: MoneyLimitProps) {
  const { t } = useTranslation('fleet');
  // Keeps what is typed, such as "12." on the way to "12.5".
  const [text, setText] = useState(cents === null ? '' : String(cents / centsPerUnit));
  return (
    <label className="field">
      <span>{label}</span>
      <input
        type="number"
        min={0}
        step="any"
        placeholder={t('market.filters.any')}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          onChange(parseLimit(event.target.value, centsPerUnit));
        }}
      />
    </label>
  );
}
