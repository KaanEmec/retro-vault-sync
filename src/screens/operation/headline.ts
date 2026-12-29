import { text } from '../../lib/text'
import type { Operation, Report } from '../../lib/types'

export const percent = ({ doneBytes, totalBytes }: Operation) =>
  totalBytes > 0 ? Math.min(100, Math.floor((doneBytes / totalBytes) * 100)) : 0

/** A report with a failed file is never complete, whatever its state says. */
export const isPartial = (report: Report) =>
  report.operation.state === 'partial' || report.failed.length > 0

/** What an ended import or export says first. */
export function headline(report: Report): string {
  const { kind, state, games } = report.operation
  if (state === 'discarded') return text.operation.discarded
  if (isPartial(report)) return text.operation.partial[kind]
  return text.operation.done[kind](kind === 'import' ? report.gamesAdded : games)
}
