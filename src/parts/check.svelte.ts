// The check of all files. It goes on while the person is elsewhere, so every place shows the
// same one.

import { api } from '../lib/api'
import { app } from '../lib/app.svelte'
import type { CheckResult, TaskProgress } from '../lib/types'

export const check = $state({ running: false, progress: null as TaskProgress | null })

/** `null` when it was stopped or failed. */
export async function checkFiles(quick = false): Promise<CheckResult | null> {
  Object.assign(check, { running: true, progress: null })
  let stop = () => {}
  try {
    stop = await api.onTaskProgress((progress) => {
      if (progress.task === 'check') check.progress = progress
    })
    return await api.checkFiles(quick)
  } catch (error) {
    app.fail(error)
    return null
  } finally {
    stop()
    check.running = false
  }
}
