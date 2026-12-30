<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { SystemFileDetails, SystemFileRow } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Condition from './Condition.svelte'

  /** What needs a file, and separately which file meets it. */
  interface Props {
    file: SystemFileRow
    /** Of the export that asks for the file. */
    exportTarget?: string
    onlocate: () => void
  }
  let { file, exportTarget, onlocate }: Props = $props()
  let details = $state.raw<SystemFileDetails | null>(null)

  $effect(() => {
    let current = true
    const id = file.id
    // Also runs after every change of the library.
    void app.summary
    api.systemFileDetails(id, exportTarget).then(
      (answer) => current && (details = answer),
      (error) => current && app.fail(error),
    )
    return () => (current = false)
  })

  const t = text.systemFiles
  const wanted = $derived(['missing', 'changed', 'optional'].includes(file.condition))
  const consequence = $derived(details?.uses.map((use) => use.consequence).join(' '))
</script>

<aside class="well" aria-label={file.name}>
  <p class="kicker">{t.groups[file.group]}</p>
  <h3>{file.name}</h3>
  <p><Condition condition={file.condition} /></p>
  {#if details && details.id === file.id}
    {#each details.uses as use, i (i)}
      <section class="part">
        <h4 class="kicker">{t.requirement}</h4>
        <Info name={t.system} value={app.systemName(use.system)} />
        <Info name={t.emulator} value={use.emulator ?? text.common.unknown} />
        {#if use.region}<Info name={t.region} value={use.region} />{/if}
        {#if use.names.length > 1}<Info name={t.names} value={use.names.join(', ')} />{/if}
        <Info
          name={t.needed}
          value={use.required === null ? text.common.unknown : t.required[String(use.required)]}
        />
      </section>
    {/each}

    <section class="part">
      <h4 class="kicker">{t.inVault}</h4>
      {#if details.path}
        <Info name={t.file}><span class="mono">{details.path}</span></Info>
        {#if details.bytes !== null}<Info name={t.size} value={bytes(details.bytes)} />{/if}
      {:else}
        <p>{t.noFile}</p>
      {/if}
    </section>

    {#if file.condition === 'verified'}
      <Notice icon="verified" tone="good" title={t.verifiedCopy} text={t.verifiedText} />
    {:else}
      <Notice
        icon={file.condition === 'optional' ? 'dash' : 'link'}
        tone={file.condition === 'missing' || file.condition === 'changed' ? 'warn' : 'plain'}
        title={t.notes[file.condition]}
        text={consequence}
      />
    {/if}
    {#if wanted}
      <Button kind="primary" icon="folder" onclick={onlocate}>{t.locate}</Button>
    {/if}
    {#if details.leftOut.length}
      <Notice icon="shield" title={t.leftOut} text={details.leftOut.join(', ')} />
    {/if}

    <section class="part">
      <h4 class="kicker">{t.linked(details.games)}</h4>
      {#if details.examples.length}
        <ul>
          {#each details.examples as game (game.id)}
            <li>
              <Button kind="link" onclick={() => app.openGame(game.id)}>{game.title}</Button>
            </li>
          {/each}
        </ul>
        {#if details.games > details.examples.length}
          <small>{t.more(details.games - details.examples.length)}</small>
        {/if}
      {/if}
    </section>
  {/if}
</aside>

<style>
  h4 {
    margin-top: 0;
  }
  .well > p:not(.kicker) {
    margin-block: 6px 14px;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
