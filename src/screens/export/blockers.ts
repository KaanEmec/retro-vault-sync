import type { ExportBlocker } from '../../lib/types'

/** What has to be solved first. */
const order: ExportBlocker['cause'][] = [
  'program_open',
  'busy',
  'other_folder',
  'device_root',
  'launch_command',
  'nothing_chosen',
  'file_too_large',
  'space',
  'conflicts',
  'risk',
]

export const inOrder = (blockers: ExportBlocker[]): ExportBlocker[] =>
  [...blockers].sort((a, b) => order.indexOf(a.cause) - order.indexOf(b.cause))

export const firstBlocker = (blockers: ExportBlocker[]) => inOrder(blockers).at(0)
