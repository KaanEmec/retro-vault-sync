<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Progress from '../../parts/Progress.svelte'
  import Line from './Line.svelte'

  /** Settings › Maintenance. It stays alive while another page is shown, so that the end of an
   *  export is still told here. */
  let { shown }: { shown: boolean } = $props()

  const words = text.settings
  let dialog = $state<'rebuild' | 'json' | null>(null)
  /** Set while search and thumbnails are rebuilt. */
  let rebuilding = $state.raw<{ done: number; total: number } | null>(null)
  let done = $state('')
  const close = () => (dialog = null)

  async function rebuild() {
    done = ''
    rebuilding = { done: 0, total: 0 }
    let stop = () => {}
    try {
      stop = await api.onTaskProgress((progress) => {
        if (progress.task === 'rebuild' && rebuilding) rebuilding = progress
      })
      await api.rebuildSearch()
      done = words.rebuilt
    } catch (error) {
      app.fail(error)
    } finally {
      stop()
      rebuilding = null
      close()
    }
  }

  async function saveJson() {
    close()
    done = ''
    try {
      const path = await api.pickSaveFile(words.jsonTitle, 'retro-vault.json')
      if (!path) return
      await api.exportJson(path)
      done = words.jsonSaved
    } catch (error) {
      app.fail(error)
    }
  }

  /** Closing the dialog of a running rebuild stops it. */
  function closeRebuild() {
    if (rebuilding) api.cancelTask('rebuild').catch((error) => app.fail(error))
    else close()
  }
</script>

{#if shown}
  <div class="heading"><h3 tabindex="-1">{words.maintenance}</h3></div>
  {#if done}<Notice icon="verified" tone="good" role="status" title={done} />{/if}
  <section>
    <h4>{words.localFiles}</h4>
    <Line icon="refresh" tone="mint" title={words.rebuild} text={words.rebuildText}>
      {#snippet action()}
        <Button icon="refresh" onclick={() => (dialog = 'rebuild')}>{words.rebuildOpen}</Button>
      {/snippet}
    </Line>
    <Line icon="doc" tone="blue" title={words.json} text={words.jsonText}>
      {#snippet action()}
        <Button icon="export" onclick={() => (dialog = 'json')}>{words.jsonOpen}</Button>
      {/snippet}
    </Line>
  </section>
  <p class="hint"><Icon name="shield" size={17} />{words.maintenanceText}</p>

  {#if dialog === 'rebuild'}
    <Dialog title={words.rebuildTitle} onclose={closeRebuild}>
      <p>{words.rebuildExplain}</p>
      {#if rebuilding}
        <Progress label={words.rebuilding} value={rebuilding.done} total={rebuilding.total} />
      {/if}
      {#snippet actions()}
        <Button onclick={closeRebuild}>{text.common.cancel}</Button>
        <Button kind="primary" icon="refresh" disabled={!!rebuilding} onclick={rebuild}>
          {words.rebuildStart}
        </Button>
      {/snippet}
    </Dialog>
  {:else if dialog === 'json'}
    <Dialog title={words.jsonTitle} onclose={close}>
      <p>{words.jsonExplain}</p>
      {#snippet actions()}
        <Button onclick={close}>{text.common.cancel}</Button>
        <Button kind="primary" icon="export" onclick={saveJson}>{words.jsonSave}</Button>
      {/snippet}
    </Dialog>
  {/if}
{/if}
