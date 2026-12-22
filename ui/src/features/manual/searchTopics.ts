import type { ManualTopicId } from './manualTopics';
import type { ManualText } from './useManualText';

/**
 * Finds the topics that contain every word of a query, ignoring case.
 *
 * @param query - What the player typed; words are separated by spaces.
 * @param topics - Topics to search, in reading order.
 * @param textOf - Text of a topic.
 * @returns Matching topics: those that match in the title first, else in
 * reading order. All topics for an empty query.
 */
export function searchTopics(
  query: string,
  topics: readonly ManualTopicId[],
  textOf: (topic: ManualTopicId) => ManualText,
): ManualTopicId[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) {
    return [...topics];
  }
  const hasAll = (text: string) => words.every((word) => text.toLowerCase().includes(word));
  const inTitle = topics.filter((topic) => hasAll(textOf(topic).title));
  const inText = topics.filter((topic) => {
    const { title, summary, body } = textOf(topic);
    return !inTitle.includes(topic) && hasAll([title, summary, ...body].join('\n'));
  });
  return [...inTitle, ...inText];
}
