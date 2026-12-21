import { useTranslation } from 'react-i18next';
import type { VpRole } from '../../bindings/VpRole';
import { useUiStore } from '../../stores/uiStore';

/** Props of {@link IntelLocked}. */
export type IntelLockedProps = {
  /** The VP role that unlocks market intelligence, as the core reports it. */
  role: VpRole;
};

/**
 * Stands in for competitor details the player cannot see yet: names the VP
 * to hire and links to the VP screen.
 */
export function IntelLocked({ role }: IntelLockedProps) {
  const { t } = useTranslation('intel');
  const setScreen = useUiStore((s) => s.setScreen);
  return (
    <div className="intel-locked">
      <p className="hint">{t('locked', { role: t(`vps:roles.${role}.name`) })}</p>
      <button type="button" onClick={() => setScreen('vps')}>
        {t('goToVps')}
      </button>
    </div>
  );
}
