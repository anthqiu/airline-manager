import { useMutation, useQueryClient } from '@tanstack/react-query';
import { type FormEvent, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Dialog } from '../../components/Dialog';
import { coreApi } from '../../services/coreApi';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';

/** Props of {@link SaveDialog}. */
export type SaveDialogProps = {
  /** Suggested save name. */
  defaultName: string;
  /** Closes the dialog. */
  onClose: () => void;
};

/** Asks for a save name and writes the save. */
export function SaveDialog({ defaultName, onClose }: SaveDialogProps) {
  const { t } = useTranslation('game');
  const client = useQueryClient();
  const showNotice = useUiStore((s) => s.showNotice);
  const [name, setName] = useState(defaultName);
  const save = useMutation({
    mutationFn: coreApi.saveGame,
    onSuccess: (fileName) => {
      void client.invalidateQueries({ queryKey: ['saves'] });
      showNotice(t('save.done', { fileName }));
      onClose();
    },
  });

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    save.mutate(name.trim());
  };

  return (
    <Dialog title={t('save.title')} onClose={onClose}>
      <form className="form" onSubmit={handleSubmit}>
        <label className="field">
          <span>{t('save.name')}</span>
          <input value={name} maxLength={60} autoFocus onChange={(e) => setName(e.target.value)} />
        </label>
        <p className="hint">{t('save.hint')}</p>
        {save.isError && <p className="error">{errorMessage(save.error)}</p>}
        <div className="button-row">
          <button type="button" onClick={onClose}>
            {t('common:cancel')}
          </button>
          <button type="submit" className="primary" disabled={!name.trim() || save.isPending}>
            {t('save.submit')}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
