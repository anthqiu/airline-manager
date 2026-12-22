import { errorHelpTopic } from '../services/errorHelp';
import { errorMessage } from '../services/errorMessage';
import { HelpButton } from './HelpButton';

/** Props of {@link ErrorNote}. */
export type ErrorNoteProps = {
  /** Whatever the rejected core command or query produced. */
  error: unknown;
  /** Extra class names. */
  className?: string;
};

/**
 * An error in the player's language, with a question mark that opens the
 * manual's advice on it when there is some.
 */
export function ErrorNote({ error, className }: ErrorNoteProps) {
  const topic = errorHelpTopic(error);
  return (
    <p className={className ? `error ${className}` : 'error'} role="alert">
      {errorMessage(error)}
      {topic && <HelpButton topic={topic} />}
    </p>
  );
}
