<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { bytes } from '../lib/format'
  import { text } from '../lib/text'
  import type { LocateMatch, LocateTarget, TaskProgress } from '../lib/types'
  import Button from './Button.svelte'
  import Dialog from './Dialog.svelte'
  import Icon from './Icon.svelte'
  import Notice from './Notice.svelte'
  import Progress from './Progress.svelte'
  import Tick from './Tick.svelte'

  /** Finds missing files. Nothing is copied before the person agrees to what is shown. */
  interface Props {
    /** What is missing. Without it a folder is searched for everything that is. */
    target?: LocateTarget
    /** The target of an export that asks for the file. */
    exportTarget?: string
    onclose: () => void
  }
  let { target, exportTarget, onclose }: Props = $props()

  /** `null` until the person has chosen a file or folder. */
  let found = $state.raw<LocateMatch[] | null>(null)
  let left = $state<string[]>([])
  let busy = $state(false)
  let searching = $state(false)
  let progress = $state.raw<TaskProgress | null>(null)
  let systemFile = $state('')

  const name = $derived(target?.kind === 'game_file' ? target.name : systemFile)
  /** One file for the one thing asked for. A folder answers with a list. */
  let single = $state(false)
  const usable = $derived((found ?? []).filter((match) => match.match !== 'different'))
  /** One file can meet two requirements, so the path alone doesn't name a match. */
  const key = (match: LocateMatch) => JSON.stringify([match.target, match.path])
  const chosen = $derived(usable.filter((match) => !left.includes(key(match))))

  $effect(() => {
    if (target?.kind !== 'system_file') return
    api
      .systemFileDetails(target.id, exportTarget)
      .then((file) => (systemFile = file.name), app.fail.bind(app))
  })

  let closed = false
  onMount(() => {
    const listening = api.onTaskProgress((now) => {
      if (now.task === 'scan') progress = now
    })
    return () => {
      closed = true
      if (searching) api.cancelTask('scan').catch((error) => app.fail(error))
      void listening.then((stop) => stop())
    }
  })

  async function work(task: () => Promise<void>) {
    busy = true
    try {
      await task()
    } catch (error) {
      app.fail(error)
      if (!closed) onclose()
    }
    busy = false
  }

  const chooseFile = () =>
    work(async () => {
      const path = await api.pickFile(text.locate.title(name), [])
      if (!path || !target) return
      found = [await api.checkFile(target, path, exportTarget)]
      single = true
      left = []
    })

  const chooseFolder = () =>
    work(async () => {
      const folder = await api.pickFolder(text.locate.folder)
      if (!folder) return
      found = null
      progress = null
      searching = true
      try {
        found = await api.findMissingFiles(folder, exportTarget)
      } finally {
        searching = false
      }
      single = false
      left = []
    })

  const accept = () =>
    work(async () => {
      await api.acceptFiles(chosen, exportTarget)
      onclose()
    })
</script>

{#snippet verdict(match: LocateMatch)}
  <Notice
    icon={match.match === 'different' ? 'missing' : match.match === 'exact' ? 'verified' : 'warn'}
    tone={match.match === 'different' ? 'bad' : match.match === 'exact' ? 'good' : 'warn'}
    role="status"
    title={text.locate.verdict[match.match]}
    text={match.match === 'different'
      ? match.reason
      : `${match.reason} ${text.locate.completes(match.games)}`}
  />
{/snippet}

<Dialog title={target ? text.locate.title(name) : text.locate.folder} {onclose}>
  <p>{target ? text.locate.intro : text.locate.folderIntro}</p>
  <div class="line">
    {#if target}
      <Button icon="doc" disabled={busy} onclick={chooseFile}>{text.locate.chooseFile}</Button>
    {/if}
    <Button icon="folder" disabled={busy} onclick={chooseFolder}>{text.locate.lookThrough}</Button>
  </div>

  {#if searching}
    <Progress
      label={text.locate.searching}
      value={progress?.done ?? 0}
      total={progress?.total ?? 0}
    />
    <small class="mono">{progress?.current || text.locate.searching}</small>
  {:else if found && single}
    {#each found as match (key(match))}
      <p class="mono">{match.path} · {bytes(match.bytes)}</p>
      {@render verdict(match)}
    {/each}
  {:else if found}
    {#each found as match (key(match))}
      <div class="match">
        {#if match.match === 'different'}
          <Icon name="missing" />
        {:else}
          <Tick
            bare
            label={match.expected}
            checked={!left.includes(key(match))}
            ontick={(ticked) =>
              (left = ticked
                ? left.filter((other) => other !== key(match))
                : [...left, key(match)])}
          />
        {/if}
        <div>
          <b>{match.expected}</b>
          <small class="mono">{match.path}</small>
          <small>
            {text.locate.verdict[match.match]} · {match.match === 'different'
              ? match.reason
              : text.locate.completes(match.games)}
          </small>
        </div>
      </div>
    {:else}
      <Notice icon="search" role="status" title={text.locate.nothing} />
    {/each}
  {/if}

  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="import" disabled={busy || !chosen.length} onclick={accept}>
      {text.locate.import(single ? 1 : chosen.length)}
    </Button>
  {/snippet}
</Dialog>

<style>
  .match {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  small {
    display: block;
  }
</style>
