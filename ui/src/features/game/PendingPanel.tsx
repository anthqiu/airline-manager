import { useTranslation } from 'react-i18next';
import type { Charge } from '../../bindings/Charge';
import { HelpButton } from '../../components/HelpButton';
import { usePending, usePendingActions } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { formatMoney } from '../../utils/format';
import { describeCommand } from './describeCommand';
import { useCommandLabels } from './useCommandLabels';

/** Props of {@link PendingPanel}. */
export type PendingPanelProps = {
  /** Closes the panel. */
  onClose: () => void;
};

/**
 * Lists the changes queued for this turn, in order, with their immediate
 * cash effect. They take effect when the turn ends.
 */
export function PendingPanel({ onClose }: PendingPanelProps) {
  const { t } = useTranslation('game');
  const locale = useLocale();
  const pending = usePending();
  const { clear } = usePendingActions();
  const labels = useCommandLabels();
  const commands = pending.data?.commands ?? [];

  return (
    <div className="popover pending-panel" role="dialog" aria-label={t('pending.title')}>
      <header className="dialog-header">
        <h2>{t('pending.title')}</h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t('common:close')}
          onClick={onClose}
        >
          ×
        </button>
      </header>
      {commands.length === 0 ? (
        <p className="empty">{t('pending.empty')}</p>
      ) : (
        <ol className="pending-list">
          {commands.map((entry, index) => {
            const cash = cashEffect(entry.applied.charges);
            return (
              <li key={index}>
                <span>{describeCommand(entry.command, t, labels, locale)}</span>
                {cash !== 0 && (
                  <span className={cash < 0 ? 'tone-negative' : 'tone-positive'}>
                    {formatMoney(cash, locale)}
                  </span>
                )}
              </li>
            );
          })}
        </ol>
      )}
      <p className="hint">
        {t('pending.hint')} <HelpButton topic="turns" />
      </p>
      {commands.length > 0 && (
        <button type="button" className="danger" onClick={() => clear.mutate()}>
          {t('pending.clear')}
        </button>
      )}
    </div>
  );
}

/** Cash paid (negative) or received (positive) when a command is applied. */
function cashEffect(charges: Charge[]): number {
  return charges.reduce(
    (sum, charge) =>
      sum +
      (charge.kind === 'aircraft_sale' || charge.kind === 'property_sale'
        ? charge.proceeds_cents
        : -charge.cents),
    0,
  );
}
