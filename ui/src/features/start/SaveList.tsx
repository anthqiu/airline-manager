import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useSaves, useStartGame } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { coreApi } from '../../services/coreApi';
import { errorMessage } from '../../services/errorMessage';

/** Lists the save files, newest first, with load and delete buttons. */
export function SaveList() {
  const { t } = useTranslation('start');
  const locale = useLocale();
  const client = useQueryClient();
  const saves = useSaves();
  const startGame = useStartGame();
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const deleteSave = useMutation({
    mutationFn: coreApi.deleteSave,
    onSuccess: () => client.invalidateQueries({ queryKey: ['saves'] }),
    onSettled: () => setConfirmDelete(null),
  });

  if (saves.isPending) {
    return <p className="hint">{t('common:loading')}</p>;
  }
  if (saves.isError) {
    return <p className="error">{errorMessage(saves.error)}</p>;
  }
  if (saves.data.length === 0) {
    return <p className="empty">{t('noSaves')}</p>;
  }
  const dateFormat = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });
  return (
    <>
      <ul className="save-list">
        {saves.data.map((save) => (
          <li key={save.fileName}>
            <div className="save-info">
              <strong>{save.airlineName}</strong>
              <span>{t('common:gameDate', save.date)}</span>
              <span className="hint">
                {save.isAutosave ? t('autosave') : save.fileName.replace(/\.airsave$/, '')} ·{' '}
                {dateFormat.format(new Date(save.savedAtUnixSeconds * 1000))}
              </span>
            </div>
            <div className="button-row">
              <button
                type="button"
                className="primary"
                disabled={startGame.isPending}
                onClick={() => startGame.mutate({ kind: 'load', fileName: save.fileName })}
              >
                {t('load')}
              </button>
              {confirmDelete === save.fileName ? (
                <button
                  type="button"
                  className="danger"
                  onClick={() => deleteSave.mutate(save.fileName)}
                >
                  {t('confirmDelete')}
                </button>
              ) : (
                <button type="button" onClick={() => setConfirmDelete(save.fileName)}>
                  {t('delete')}
                </button>
              )}
            </div>
          </li>
        ))}
      </ul>
      {startGame.isError && <p className="error">{errorMessage(startGame.error)}</p>}
      {deleteSave.isError && <p className="error">{errorMessage(deleteSave.error)}</p>}
    </>
  );
}
