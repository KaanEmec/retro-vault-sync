<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameRef, SystemFileDetails, SystemFileRow } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import VirtualRows from '../../parts/VirtualRows.svelte'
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
  /** Every linked game, once the person asked for them. */
  let all = $state.raw<GameRef[] | null>(null)
  const ROW = 28
  let scrollTop = $state(0)

  $effect(() => {
    let current = true
    const id = file.id
    // Also runs after every change of the library.
    void app.summary
    all = null
    api.systemFileDetails(id, exportTarget).then(
      (answer) => current && (details = answer),
      (error) => current && app.fail(error),
    )
    return () => (current = false)
  })

  async function showAll() {
    const { id } = file
    try {
      const games = await api.systemFileGames(id, exportTarget)
      if (id === file.id) all = games
    } catch (error) {
      app.fail(error)
    }
  }

  const t = text.systemFiles
  const wanted = $derived(['missing', 'changed', 'optional'].includes(file.condition))
  const consequence = $derived(details?.uses.map((use) => use.consequence).join(' '))
</script>

{#snippet link(game: GameRef)}
  <Button kind="link" onclick={() => app.openGame(game.id)}>{game.title}</Button>
{/snippet}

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
      {#if all}
        <div class="all" style:height="{Math.min(all.length, 12.5) * ROW}px">
          <VirtualRows total={all.length} rowHeight={ROW} bind:scrollTop onview={() => {}}>
            {#snippet row(index)}
              <div class="ellipsis" style:height="{ROW}px">{@render link(all![index]!)}</div>
            {/snippet}
          </VirtualRows>
        </div>
      {:else if details.examples.length}
        <ul>
          {#each details.examples as game (game.id)}
            <li>{@render link(game)}</li>
          {/each}
        </ul>
        {#if details.games > details.examples.length}
          <Button kind="link" icon="down" onclick={showAll}>{t.showAll(details.games)}</Button>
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
  .all {
    display: flex;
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
