import { api } from './api'
import { app } from './app.svelte'
import type { TaskProgress } from './types'

/** The download of the project's game database. It goes on while the person is elsewhere, so
 *  every place sees the same one. */
export const download = $state({
  running: false,
  stopped: false,
  progress: null as TaskProgress | null,
})

/** Only after a yes. `true` once the database is in. */
export async function downloadGameDatabase(): Promise<boolean> {
  Object.assign(download, { running: true, stopped: false, progress: null })
  let stop = () => {}
  try {
    stop = await api.onTaskProgress((progress) => {
      if (progress.task === 'database') download.progress = progress
    })
    await api.downloadGameDatabase()
    return true
  } catch (error) {
    download.stopped = true
    app.fail(error)
    return false
  } finally {
    stop()
    download.running = false
  }
}

export function stopDownload() {
  api.cancelTask('database').catch((error) => app.fail(error))
}
