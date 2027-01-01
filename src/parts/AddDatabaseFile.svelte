<script lang="ts">
  import { api } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { text } from '../lib/text'
  import type { Database, DatabaseFile, DatabaseSource, System, TaskProgress } from '../lib/types'
  import Button from './Button.svelte'
  import Dialog from './Dialog.svelte'
  import Progress from './Progress.svelte'
  import Select from './Select.svelte'

  /** Reads a dropped or picked list file, or downloads a database that the person said yes to,
   *  shows what it brings and adds it after a yes, or as the newer version of the database that
   *  it `replaces`. `onadded` follows once every game was looked up in it. */
  let {
    path = '',
    source = null,
    replaces = null,
    onadded,
    onclose,
  }: {
    path?: string
    source?: DatabaseSource | null
    replaces?: Database | null
    onadded?: (id: string) => void
    onclose: () => void
  } = $props()

  const words = text.gameDatabase
  const name = $derived(source?.name ?? path.split(/[\\/]/).pop() ?? path)
  const busy = $derived(source ? words.downloadingSource(name) : words.reading(name))
  let file = $state.raw<DatabaseFile | null>(null)
  let progress = $state.raw<TaskProgress | null>(null)
  let systems = $state.raw<System[]>([])
  /** The person's answer per console name. An empty value leaves it out. */
  let chosen = $state<Record<string, string | null>>({})
  /** A large pack takes a while to add, and the dialog stays until it is in. */
  let adding = $state(false)

  $effect(() => {
    let stop = () => {}
    let closed = false
    void (async () => {
      try {
        stop = await api.onTaskProgress((next) => {
          if (next.task === 'database-file') progress = next
        })
        const reading = source ? api.downloadDatabase(source.id) : api.readDatabaseFile(path)
        const [read, all] = await Promise.all([reading, api.allSystems()])
        if (closed) return
        systems = all
        file = read
        chosen = Object.fromEntries(read.consoles.map((one) => [one.name, one.system]))
      } catch (error) {
        if (!closed) {
          onclose()
          if ((error as { kind?: string }).kind !== 'cancelled') app.fail(error)
        }
      } finally {
        stop()
      }
    })()
    return () => (closed = true)
  })

  /** Unknown ones first, then by name. */
  const consoles = $derived(
    [...(file?.consoles ?? [])].sort(
      (a, b) =>
        Number(a.system !== null) - Number(b.system !== null) || a.name.localeCompare(b.name),
    ),
  )
  const kept = $derived(consoles.filter((one) => chosen[one.name]))
  const games = $derived(kept.reduce((sum, one) => sum + one.games, 0))
  const systemCount = $derived(new Set(kept.map((one) => chosen[one.name])).size)
  const nameOf = (id: string) => systems.find((system) => system.id === id)?.name ?? id

  function options(suggestion: string | null) {
    return [
      { value: null, label: words.chooseSystem },
      { value: '', label: words.leaveOut },
      ...(suggestion
        ? [{ value: suggestion, label: nameOf(suggestion), group: words.suggested }]
        : []),
      ...systems
        .filter((system) => system.id !== suggestion)
        .map(({ id, name }) => ({ value: id, label: name, group: words.allSystems })),
    ]
  }

  async function close() {
    if (adding) return
    if (!file) await api.cancelTask('database-file').catch(() => {})
    else await api.forgetDatabaseFile().catch(() => {})
    onclose()
  }

  async function add() {
    adding = true
    try {
      const answers = Object.fromEntries(
        consoles.map((one) => [one.name, chosen[one.name] || null]),
      )
      const id = await api.addDatabaseFile(answers, replaces?.id ?? null)
      // Before `onclose`, which forgets what was added.
      onadded?.(id)
      onclose()
    } catch (error) {
      app.fail(error)
    } finally {
      adding = false
    }
  }
</script>

<Dialog title={replaces ? words.replaceTitle : words.addFileTitle} onclose={close}>
  {#if replaces}<p>{replaces.name} · {replaces.version}</p>{/if}
  {#if !file}
    <Progress label={busy} value={progress?.done ?? 0} total={progress?.total ?? 0} />
    <small role="status">
      {progress?.total ? words.readingProgress(progress.done, progress.total) : busy}
    </small>
  {:else}
    <p><b>{file.name}</b></p>
    <p role="status">{words.brings(games, systemCount)}</p>
    {#if consoles.length}
      <ul class="consoles" aria-label={text.import.allSystems}>
        {#each consoles as one (one.name)}
          <li>
            <div class="grow">
              <span>{one.name}</span>
              <small>
                {one.system === null ? `${words.unknown} · ` : ''}{words.lists(
                  one.lists,
                  one.games,
                )}
              </small>
            </div>
            <Select
              label={words.systemOf(one.name)}
              small
              value={chosen[one.name] ?? null}
              options={options(one.system)}
              onchoose={(system) => (chosen[one.name] = system)}
            />
          </li>
        {/each}
      </ul>
    {/if}
    {#each file.support as support (support.name)}
      <p>{support.name}: {words.support(support.sets)}</p>
    {/each}
    {#if file.skipped.length}
      <details>
        <summary>{words.skipped(file.skipped.length)}</summary>
        <ul>
          {#each file.skipped.slice(0, 20) as skipped (skipped.name)}
            <li><span>{skipped.name}</span> <small>{skipped.reason}</small></li>
          {/each}
        </ul>
        {#if file.skipped.length > 20}<small>{words.more(file.skipped.length - 20)}</small>{/if}
      </details>
    {/if}
    {#if !kept.length && !file.support.length}<p>{words.nothing}</p>{/if}
  {/if}
  {#snippet actions()}
    {#if adding}<small role="status">{words.adding(name)}</small>{/if}
    <Button disabled={adding} onclick={close}>{text.common.cancel}</Button>
    <Button
      kind="primary"
      icon="import"
      disabled={adding || !file || (!kept.length && !file.support.length)}
      onclick={add}
    >
      {replaces ? words.replace : words.add}
    </Button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0 0 8px;
  }
  .consoles {
    display: grid;
    gap: 6px;
    max-height: 320px;
    overflow: auto;
    margin: 0 0 8px;
    padding: 0;
    list-style: none;
  }
  .consoles li {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .grow {
    flex: 1;
    display: grid;
  }
  small {
    color: var(--muted);
  }
</style>
