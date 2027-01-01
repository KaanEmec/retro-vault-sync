<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes, dateTime } from '../../lib/format'
  import { usesDiscs } from '../../lib/systems'
  import { text } from '../../lib/text'
  import type { GameDetails } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Status from '../../parts/Status.svelte'
  import Condition from '../system-files/Condition.svelte'
  import Disclosure from './Disclosure.svelte'

  interface Props {
    game: GameDetails
    onchange: (game: GameDetails) => void
  }
  let { game, onchange }: Props = $props()
  let roms: ReturnType<typeof Disclosure>
  export function reveal() {
    return roms.reveal()
  }

  async function useTitle(title: string) {
    try {
      onchange(await api.saveDetails(game.id, { set: { title }, revert: [] }))
    } catch (error) {
      app.fail(error)
    }
  }

  const icon = $derived(usesDiscs(game.system) ? 'disc' : 'cart')
  const known = $derived(game.recognised)
  const list = $derived(
    known &&
      [text.details.databases[known.database] ?? known.database, known.list, known.version]
        .filter(Boolean)
        .join(' · '),
  )
  const label = $derived.by(() => {
    const discs = (files: typeof game.files) => new Set(files.flatMap(({ disc }) => disc ?? []))
    const all = discs(game.files).size
    if (all < 2) return text.details.files
    const missing = discs(game.files.filter(({ status }) => status === 'missing')).size
    return `${text.details.files} · ${text.details.discs(all - missing, all)}`
  })
</script>

<div class="files">
  <Disclosure bind:this={roms} {icon} {label}>
    <div class="file">
      <Icon name={known?.verified ? 'verified' : known ? 'check' : 'unknown'} />
      <div>
        {#if known}
          <b>
            {known.verified
              ? text.details.knownGood
              : game.arcadeSet
                ? text.details.knownByName
                : text.details.recognisedBy[known.by]}
          </b>
          {#if known.verified}<small>{text.details.recognisedBy[known.by]}</small>{/if}
          <small>{list}</small>
          {#if game.arcadeSet === 'name'}
            {#if known.lacks}
              {const { missing, other, parent } = $derived(known.lacks)}
              <small>{text.details.otherVersion}</small>
              {#if missing.length}<small>{text.details.lacksFiles(...missing)}</small>{/if}
              {#if other.length}<small>{text.details.otherContent(...other)}</small>{/if}
              {#if parent}<small>{text.details.needsParent(parent)}</small>{/if}
            {:else}
              <small>{text.details.notCompared}</small>
            {/if}
          {/if}
          {#each known.differs as { field, value } (field)}
            <small>{text.details.inList(field, value)}</small>
            {#if field === 'title'}
              <Button kind="link" onclick={() => useTitle(value)}>{text.details.useTitle}</Button>
            {/if}
          {/each}
        {:else if app.summary?.gameDatabase}
          <b>{text.details.notRecognised}</b>
          <small>{text.details.notRecognisedText}</small>
        {:else}
          <b>{text.details.noDatabase}</b>
          <small>{text.details.noDatabaseText}</small>
        {/if}
      </div>
    </div>
    {#each game.files as file}
      <div class="file">
        <Icon name={icon} />
        <div>
          <b>{file.name}</b>
          <span class="line">
            {#if file.bytes}<small>{bytes(file.bytes)}</small>{/if}
            <Status status={file.status} set={game.arcadeSet} />
          </span>
          <small class="mono">{file.path}</small>
          <small>
            {file.checkedAt
              ? text.details.checked(dateTime(file.checkedAt))
              : text.details.notChecked}
          </small>
          {#if file.source}<small>{text.details.source} · {file.source}</small>{/if}
        </div>
      </div>
    {/each}
  </Disclosure>
</div>
{#if game.systemFiles.length}
  <div class="files">
    <Disclosure icon="chip" label={text.details.relatedFiles}>
      {#each game.systemFiles as file (file.id)}
        <button type="button" onclick={() => app.go({ name: 'system-files', file: file.id })}>
          <span class="name">
            <b>{file.name}</b>
            <small>{file.usedBy}</small>
          </span>
          <Condition condition={file.condition} />
        </button>
      {/each}
    </Disclosure>
  </div>
{/if}

<style>
  .files {
    border-top: 1px solid var(--line);
  }
  .file {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    font-size: 12px;
    line-height: 1.45;
  }
  .file + .file {
    margin-top: 12px;
  }
  .file > :global(svg) {
    margin-top: 2px;
    color: var(--muted);
  }
  b {
    font-weight: 520;
  }
  small {
    display: block;
    margin-top: 3px;
    font-size: 11px;
  }
  .line {
    gap: 0 9px;
  }
  .line :global(span) {
    margin-top: 3px;
    font-size: 11px;
  }
  button {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 9px;
    width: calc(100% + 12px);
    margin-inline: -6px;
    padding: 6px;
    font-size: 12px;
    text-align: left;
  }
  .name {
    flex: 1;
    min-width: 105px;
  }
</style>
