import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { LanguageSelect } from '../../components/LanguageSelect';
import { useEndTurn, usePending, usePendingActions } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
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
 * pending queue with undo and redo, save, main menu, end turn and the
 * interface language.
 */
export function TopBar({ overview }: TopBarProps) {
  const { t } = useTranslation('game');
  const locale = useLocale();
  const pending = usePending();
  const { undo, redo } = usePendingActions();
  const endTurn = useEndTurn();
  const leaveGame = useUiStore((s) => s.leaveGame);
  const openManual = useUiStore((s) => s.openManual);
  const [isPendingOpen, setIsPendingOpen] = useState(false);
  const [isSaveOpen, setIsSaveOpen] = useState(false);
  // Under the macOS overlay title bar, the top bar is where the window is dragged.
  const dragRegion = useShellStore((s) => s.shell.overlayTitleBar) ? true : undefined;
  const [isLeaving, setIsLeaving] = useState(false);
  const pendingCount = pending.data?.commands.length ?? 0;
  const cashAfter = overview.cashCents - overview.pendingChargesCents;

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
            })}{' '}
            <HelpButton topic="fix_cash" />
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
          title={t('top.undo')}
          aria-label={t('top.undo')}
          disabled={!pending.data?.canUndo || undo.isPending}
          onClick={() => undo.mutate()}
        >
          ↶
        </button>
        <button
          type="button"
          title={t('top.redo')}
          aria-label={t('top.redo')}
          disabled={!pending.data?.canRedo || redo.isPending}
          onClick={() => redo.mutate()}
        >
          ↷
        </button>
        <button type="button" data-tour="manual" onClick={() => openManual()}>
          {t('manual:open')}
        </button>
        <button type="button" onClick={() => setIsSaveOpen(true)}>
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
          data-tour="end-turn"
          disabled={overview.bankrupt || endTurn.isPending}
          onClick={() => endTurn.mutate()}
        >
          {t('top.endTurn')}
        </button>
        <LanguageSelect />
      </div>
      {endTurn.isError && <ErrorNote error={endTurn.error} className="top-error" />}
      {isSaveOpen && (
        <SaveDialog
          defaultName={`${overview.name} ${overview.date.year}-${String(overview.date.month).padStart(2, '0')}`}
          onClose={() => setIsSaveOpen(false)}
        />
      )}
    </header>
  );
}
