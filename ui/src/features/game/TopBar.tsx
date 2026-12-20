import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { useEndTurn, usePending, usePendingActions } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { registerAppActions } from '../../services/appActions';
import { errorMessage } from '../../services/errorMessage';
import { withShortcut } from '../../services/shortcuts';
import { useShellStore } from '../../stores/shellStore';
import { useUiStore } from '../../stores/uiStore';
import { formatMoney } from '../../utils/format';
import { PendingPanel } from './PendingPanel';
import { SaveDialog } from './SaveDialog';

/** Props of {@link TopBar}. */
export type TopBarProps = {
  /** The company overview, including queued changes. */
  overview: CompanyOverview;
};

/**
 * The bar across the top of the game: airline, date, cash and debt, the
 * pending queue with undo and redo, save, main menu and end turn.
 *
 * @remarks
 * Undo, redo, save and end turn are also app actions, so keyboard shortcuts
 * and the macOS menu reach them; tooltips show each platform's shortcut.
 */
export function TopBar({ overview }: TopBarProps) {
  const { t } = useTranslation('game');
  const locale = useLocale();
  const pending = usePending();
  const { undo, redo } = usePendingActions();
  const endTurn = useEndTurn();
  const leaveGame = useUiStore((s) => s.leaveGame);
  const [isPendingOpen, setIsPendingOpen] = useState(false);
  const isSaveOpen = useUiStore((s) => s.isSaveDialogOpen);
  const setIsSaveOpen = useUiStore((s) => s.setSaveDialogOpen);
  const platform = useShellStore((s) => s.shell.platform);
  // Under the macOS overlay title bar, the top bar is where the window is dragged.
  const dragRegion = useShellStore((s) => s.shell.overlayTitleBar) ? true : undefined;
  const [isLeaving, setIsLeaving] = useState(false);
  const pendingCount = pending.data?.commands.length ?? 0;
  const cashAfter = overview.cashCents - overview.pendingChargesCents;
  const canUndo = Boolean(pending.data?.canUndo) && !undo.isPending;
  const canRedo = Boolean(pending.data?.canRedo) && !redo.isPending;
  const canEndTurn = !overview.bankrupt && !endTurn.isPending;

  useEffect(
    () =>
      registerAppActions({
        save: () => setIsSaveOpen(true),
        undo: () => canUndo && undo.mutate(),
        redo: () => canRedo && redo.mutate(),
        endTurn: () => canEndTurn && endTurn.mutate(),
      }),
    [canUndo, canRedo, canEndTurn, undo, redo, endTurn, setIsSaveOpen],
  );

  return (
    <header className="top-bar" data-tauri-drag-region={dragRegion}>
      <div className="airline" data-tauri-drag-region={dragRegion}>
        <strong>{overview.name}</strong>
        <span>{t('common:gameDate', overview.date)}</span>
      </div>
      <dl className="top-stats">
        <div>
          <dt>{t('top.cash')}</dt>
          <dd className={cashAfter < 0 ? 'tone-negative' : undefined}>
            {formatMoney(overview.cashCents, locale, true)}
            {overview.pendingChargesCents !== 0 && (
              <span className="hint"> → {formatMoney(cashAfter, locale, true)}</span>
            )}
          </dd>
        </div>
        <div>
          <dt>{t('top.debt')}</dt>
          <dd>{formatMoney(overview.debtCents, locale, true)}</dd>
        </div>
        <div>
          <dt>{t('top.fleet')}</dt>
          <dd>
            {overview.activeAircraft}
            {overview.aircraftOnOrder > 0 && (
              <span className="hint"> +{overview.aircraftOnOrder}</span>
            )}
          </dd>
        </div>
        <div>
          <dt>{t('top.routes')}</dt>
          <dd>{overview.openRoutes}</dd>
        </div>
      </dl>
      {overview.bankrupt ? (
        <span className="chip tone-negative">{t('top.bankrupt')}</span>
      ) : (
        overview.negativeCashTurns > 0 && (
          <span className="chip tone-warning">
            {t('top.negativeCash', {
              months: overview.negativeCashTurns,
              limit: overview.bankruptcyAfterNegativeTurns,
            })}
          </span>
        )
      )}
      <div className="top-actions">
        <div className="pending-anchor">
          <button
            type="button"
            aria-expanded={isPendingOpen}
            onClick={() => setIsPendingOpen((open) => !open)}
          >
            {t('top.pending', { n: pendingCount })}
          </button>
          {isPendingOpen && <PendingPanel onClose={() => setIsPendingOpen(false)} />}
        </div>
        <button
          type="button"
          title={withShortcut(t('top.undo'), 'undo', platform)}
          aria-label={t('top.undo')}
          disabled={!canUndo}
          onClick={() => undo.mutate()}
        >
          ↶
        </button>
        <button
          type="button"
          title={withShortcut(t('top.redo'), 'redo', platform)}
          aria-label={t('top.redo')}
          disabled={!canRedo}
          onClick={() => redo.mutate()}
        >
          ↷
        </button>
        <button
          type="button"
          title={withShortcut(t('top.save'), 'save', platform)}
          onClick={() => setIsSaveOpen(true)}
        >
          {t('top.save')}
        </button>
        {isLeaving ? (
          <button type="button" className="danger" onClick={leaveGame}>
            {t('top.confirmMenu')}
          </button>
        ) : (
          <button
            type="button"
            onClick={() => setIsLeaving(true)}
            onBlur={() => setIsLeaving(false)}
          >
            {t('top.menu')}
          </button>
        )}
        <button
          type="button"
          className="primary end-turn"
          title={withShortcut(t('top.endTurn'), 'endTurn', platform)}
          disabled={!canEndTurn}
          onClick={() => endTurn.mutate()}
        >
          {t('top.endTurn')}
        </button>
      </div>
      {endTurn.isError && <p className="error top-error">{errorMessage(endTurn.error)}</p>}
      {isSaveOpen && (
        <SaveDialog
          defaultName={`${overview.name} ${overview.date.year}-${String(overview.date.month).padStart(2, '0')}`}
          onClose={() => setIsSaveOpen(false)}
        />
      )}
    </header>
  );
}
