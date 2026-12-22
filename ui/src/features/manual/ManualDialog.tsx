import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useUiStore } from '../../stores/uiStore';
import { MANUAL_CHAPTERS, MANUAL_TOPICS, type ManualTopicId, TOPIC_LINKS } from './manualTopics';
import { searchTopics } from './searchTopics';
import { type ManualText, useManualText } from './useManualText';

/** Shows the manual over everything else while the UI store has a topic open. */
export function Manual() {
  const topic = useUiStore((s) => s.manualTopic);
  return topic === null ? null : <ManualDialog topic={topic} />;
}

/**
 * The manual: a searchable list of topics beside the open one, with links
 * to related topics, the screen it is about and the quick tour.
 */
function ManualDialog({ topic }: { topic: ManualTopicId }) {
  const { t } = useTranslation('manual');
  const { textOf } = useManualText();
  const close = useUiStore((s) => s.closeManual);
  const openTopic = useUiStore((s) => s.openManual);
  const setScreen = useUiStore((s) => s.setScreen);
  const startTour = useUiStore((s) => s.startTour);
  const isInGame = useUiStore((s) => s.isInGame);
  const [query, setQuery] = useState('');
  const article = useRef<HTMLElement>(null);
  const contents = useRef<HTMLDivElement>(null);

  // The manual can lie over another dialog that also closes on Escape; the
  // capture phase lets the manual take the key first.
  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        close();
      }
    };
    window.addEventListener('keydown', handleKey, { capture: true });
    return () => window.removeEventListener('keydown', handleKey, { capture: true });
  }, [close]);

  useEffect(() => {
    article.current?.scrollTo?.({ top: 0 });
    contents.current
      ?.querySelector('[aria-current="page"]')
      ?.scrollIntoView?.({ block: 'nearest' });
  }, [topic]);

  const isSearching = query.trim() !== '';
  const matches = textOf && isSearching ? searchTopics(query, MANUAL_TOPICS, textOf) : [];
  const { screen, related } = TOPIC_LINKS[topic];

  const topicLink = (id: ManualTopicId) => (
    <li key={id}>
      <button
        type="button"
        aria-current={id === topic ? 'page' : undefined}
        onClick={() => openTopic(id)}
      >
        {t(`topics.${id}.title`)}
      </button>
    </li>
  );

  return (
    <div
      className="dialog-backdrop manual-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          close();
        }
      }}
    >
      <div
        className="dialog dialog-wide dialog-tall"
        role="dialog"
        aria-modal="true"
        aria-label={t('title')}
      >
        <header className="dialog-header">
          <h2>{t('title')}</h2>
          {isInGame && (
            <div className="dialog-header-actions">
              <button type="button" onClick={startTour}>
                {t('startTour')}
              </button>
            </div>
          )}
          <button
            type="button"
            className="icon-button"
            aria-label={t('common:close')}
            onClick={close}
          >
            ×
          </button>
        </header>
        <div className="dialog-body manual-body">
          <nav className="manual-contents" aria-label={t('contents')}>
            <input
              type="search"
              value={query}
              placeholder={t('search')}
              aria-label={t('search')}
              onChange={(event) => setQuery(event.target.value)}
            />
            <div className="manual-topics" ref={contents}>
              {!isSearching ? (
                MANUAL_CHAPTERS.map((chapter) => (
                  <section key={chapter.id}>
                    <h3>{t(`chapters.${chapter.id}`)}</h3>
                    <ul>{chapter.topics.map(topicLink)}</ul>
                  </section>
                ))
              ) : matches.length > 0 ? (
                <ul>{matches.map(topicLink)}</ul>
              ) : (
                <p className="empty">{t('noMatches', { query: query.trim() })}</p>
              )}
            </div>
          </nav>
          <article className="manual-article" ref={article}>
            {textOf ? (
              <TopicText text={textOf(topic)} />
            ) : (
              <p className="hint">{t('common:loading')}</p>
            )}
            {isInGame && screen && (
              <button
                type="button"
                onClick={() => {
                  setScreen(screen);
                  close();
                }}
              >
                {t('goToScreen', { screen: t(`game:nav.${screen}`) })}
              </button>
            )}
            <h3>{t('related')}</h3>
            <ul className="manual-related">
              {related.map((id) => (
                <li key={id}>
                  <button type="button" className="link-button" onClick={() => openTopic(id)}>
                    {t(`topics.${id}.title`)}
                  </button>
                </li>
              ))}
            </ul>
          </article>
        </div>
      </div>
    </div>
  );
}

/** One topic's heading, lead and paragraphs; runs of `- ` lines become lists. */
function TopicText({ text }: { text: ManualText }) {
  const blocks: (string | string[])[] = [];
  for (const line of text.body) {
    const last = blocks[blocks.length - 1];
    if (!line.startsWith('- ')) {
      blocks.push(line);
    } else if (Array.isArray(last)) {
      last.push(line.slice(2));
    } else {
      blocks.push([line.slice(2)]);
    }
  }
  return (
    <>
      <h2>{text.title}</h2>
      <p className="manual-lead">{text.summary}</p>
      {blocks.map((block, index) =>
        Array.isArray(block) ? (
          <ul key={index}>
            {block.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        ) : (
          <p key={index}>{block}</p>
        ),
      )}
    </>
  );
}
