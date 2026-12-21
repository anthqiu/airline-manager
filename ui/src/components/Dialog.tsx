import { type ReactNode, useEffect } from 'react';
import { useTranslation } from 'react-i18next';

/** Props of {@link Dialog}. */
export type DialogProps = {
  /** Heading, also the accessible name. */
  title: string;
  /** Called on Escape, a click outside or the close button. */
  onClose: () => void;
  /** Dialog content. */
  children: ReactNode;
  /** Buttons shown at the bottom. */
  footer?: ReactNode;
  /** Use the wide layout for tables. */
  isWide?: boolean;
  /**
   * Fix the dialog to one height (the window's, up to a maximum) instead of
   * sizing it to its content, so it does not jump when the content changes.
   * The body then fills the space; its children scroll themselves.
   */
  isTall?: boolean;
  /** Controls shown in the header, left of the close button. */
  headerActions?: ReactNode;
};

/** A modal dialog over a dimmed backdrop. */
export function Dialog({
  title,
  onClose,
  children,
  footer,
  isWide = false,
  isTall = false,
  headerActions,
}: DialogProps) {
  const { t } = useTranslation();
  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [onClose]);

  return (
    <div
      className="dialog-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        className={['dialog', isWide && 'dialog-wide', isTall && 'dialog-tall']
          .filter(Boolean)
          .join(' ')}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <header className="dialog-header">
          <h2>{title}</h2>
          {headerActions && <div className="dialog-header-actions">{headerActions}</div>}
          <button type="button" className="icon-button" aria-label={t('close')} onClick={onClose}>
            ×
          </button>
        </header>
        <div className="dialog-body">{children}</div>
        {footer && <footer className="dialog-footer">{footer}</footer>}
      </div>
    </div>
  );
}
