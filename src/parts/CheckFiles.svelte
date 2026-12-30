<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'
  import type { CheckResult, TaskProgress } from '../lib/types'
  import Button from './Button.svelte'
  import Progress from './Progress.svelte'

  /** Checks every file of the vault. It can take long, so it shows how far it is and stops. */
  let { ondone }: { ondone: (result: CheckResult) => void } = $props()

  let running = $state(false)
  let progress = $state.raw<TaskProgress | null>(null)

  onMount(() => {
    const listening = api.onTaskProgress((now) => {
      if (now.task === 'check') progress = now
    })
    return () => void listening.then((stop) => stop())
  })

  async function check() {
    running = true
    progress = null
    try {
      ondone(await api.checkFiles())
    } catch (error) {
      app.fail(error)
    }
    running = false
  }
</script>

{#if running}
  <div class="running">
    <div>
      <Progress
        label={text.check.checking}
        value={progress?.done ?? 0}
        total={progress?.total ?? 0}
      />
      <small>{progress?.current || text.check.checking}</small>
    </div>
    <Button onclick={() => api.cancelTask('check')}>{text.check.stop}</Button>
  </div>
{:else}
  <Button icon="scan" onclick={check}>{text.check.start}</Button>
{/if}

<style>
  .running {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .running > div {
    display: grid;
    gap: 4px;
    width: 190px;
  }
</style>
