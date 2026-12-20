import { useTranslation } from 'react-i18next';
import type { TurnProgress } from '../../bindings/TurnProgress';

/** Props of {@link TurnProgressOverlay}. */
export type TurnProgressOverlayProps = {
  /** The stage being run. */
  progress: TurnProgress;
};

/** Blocks the screen while a turn is settled and names the running stage. */
export function TurnProgressOverlay({ progress }: TurnProgressOverlayProps) {
  const { t } = useTranslation('game');
  return (
    <div
      className="dialog-backdrop"
      role="alertdialog"
      aria-busy="true"
      aria-label={t('turn.title')}
    >
      <div className="dialog turn-progress">
        <h2>{t('turn.title')}</h2>
        <p>
          {t('turn.stage', { number: progress.number, count: progress.count })} ·{' '}
          {t(`turn.stages.${progress.stage}`)}
        </p>
        <progress value={progress.number} max={progress.count} />
      </div>
    </div>
  );
}
