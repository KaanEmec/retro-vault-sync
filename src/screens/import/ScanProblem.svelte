<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { errorText, text } from '../../lib/text'
  import type { ApiError } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Others from './Others.svelte'

  interface Props {
    name: string
    path: string
    problem: unknown
    onback: () => void
    onretry: () => void
    /** Says where a folder from the source's settings is. */
    onlocate: (configured: string, folder: string) => void
  }
  let { name, path, problem, onback, onretry, onlocate }: Props = $props()

  const { kind, folder, others } = $derived(problem as Partial<ApiError>)
  const message = $derived(
    folder
      ? {
          title: text.import.whereIs[folder.holds],
          text:
            folder.games === null
              ? text.import.whereIsText(folder.configured)
              : folder.suggestion === folder.configured
                ? text.import.gamesOutsideText(folder.configured, folder.games)
                : text.import.whereAreGamesText(folder.configured, folder.games),
        }
      : (kind && text.import.problems[kind]) || errorText(problem),
  )
  /** Only a new look at the same place can help here. */
  const mayRetry = $derived(!folder && kind !== 'source_empty' && kind !== 'source_in_vault')

  async function choose(configured: string) {
    try {
      const chosen = await api.pickFolder(message.title)
      if (chosen) onlocate(configured, chosen)
    } catch (error) {
      app.fail(error)
    }
  }
</script>

<div class="stage welcome">
  <div class="kicker">{name}</div>
  <h2 {@attach arrive}>{message.title}</h2>
  <p>{message.text} {text.import.unchanged}</p>
  <p class="mono">
    {folder?.linkTo ? text.import.linkTo(folder.linkTo) : (folder?.suggestion ?? path)}
  </p>
  <Others others={others ?? []} />
  <div class="actions">
    <Button kind="plain" icon="prev" onclick={onback}>{text.import.another}</Button>
    {#if folder}
      {#if folder.holds === 'artwork' || folder.games !== null}
        <Button onclick={() => onlocate(folder.configured, '')}>
          {folder.holds === 'artwork' ? text.import.withoutArtwork : text.import.withoutGames}
        </Button>
      {/if}
      <Button
        kind={folder.suggestion ? undefined : 'primary'}
        icon="folder"
        onclick={() => choose(folder.configured)}
      >
        {text.import.chooseFolder}
      </Button>
      {#if folder.suggestion}
        <Button
          kind="primary"
          icon="folder"
          onclick={() => onlocate(folder.configured, folder.suggestion!)}
        >
          {text.import.useFolder}
        </Button>
      {/if}
    {:else if mayRetry}
      <Button kind="primary" icon="refresh" onclick={onretry}>{text.import.retry}</Button>
    {/if}
  </div>
</div>
