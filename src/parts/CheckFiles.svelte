<script lang="ts">
  import { api } from '../lib/api'
  import { text } from '../lib/text'
  import type { CheckResult } from '../lib/types'
  import Button from './Button.svelte'
  import { check, checkFiles } from './check.svelte'
  import Progress from './Progress.svelte'

  /** Checks every file of the vault. It can take long, so it shows how far it is and stops. */
  let { ondone }: { ondone: (result: CheckResult) => void } = $props()

  async function start() {
    const result = await checkFiles()
    if (result) ondone(result)
  }
</script>

{#if check.running}
  <div class="running">
    <div>
      <Progress
        label={text.check.checking}
        value={check.progress?.done ?? 0}
        total={check.progress?.total ?? 0}
      />
      <small>{check.progress?.current || text.check.checking}</small>
    </div>
    <Button onclick={() => api.cancelTask('check')}>{text.check.stop}</Button>
  </div>
{:else}
  <Button icon="scan" onclick={start}>{text.check.start}</Button>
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
