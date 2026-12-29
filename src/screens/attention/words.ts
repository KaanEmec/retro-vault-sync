import { text } from '../../lib/text'
import type { Question } from '../../lib/types'

/** One line that says what a question is about. */
export function difference(question: Question): string {
  const { current, incoming } = question
  const field = incoming.field ? `${text.fields[incoming.field]}: ` : ''
  return current ? `${field}${current.text} → ${incoming.text}` : `${field}${incoming.text}`
}

export const questionTitle = (question: Question) => question.game?.title ?? question.incoming.text
