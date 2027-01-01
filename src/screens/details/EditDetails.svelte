<script lang="ts" module>
  /** What was typed and neither saved nor discarded, by vault and game. When the drive drops out
   *  for a moment the dialog goes away, and it comes back with these. */
  export const drafts = new Map<string, Record<string, string>>()
  const vault = () => (app.vault?.state === 'open' ? app.vault.vault.id : '')
  const keyOf = (game: number) => `${vault()} ${game}`

  export const hasDraft = (game: number) => drafts.has(keyOf(game))
</script>

<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { genreNames } from '../../lib/genres'
  import { errorText, text } from '../../lib/text'
  import type { DetailChanges, Field, GameDetails } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Notice from '../../parts/Notice.svelte'
  import TextField from '../../parts/TextField.svelte'
  import Disclosure from './Disclosure.svelte'
  import { coreFields, isRealDate } from './values'

  interface Props {
    game: GameDetails
    onsaved: (game: GameDetails) => void
    onclose: () => void
  }
  let { game, onsaved, onclose }: Props = $props()
  const id = $props.id()

  const first: Field[] = ['title', ...coreFields]
  const more: Field[] = ['sort_title', 'alt_titles', 'series', 'revision', 'region', 'language']
  /** Short values, two on a line. */
  const halves: Field[] = [
    'release_date',
    'players',
    'developer',
    'publisher',
    'region',
    'language',
  ]
  const fields: Field[] = [...first, 'description', ...more]

  // Everything is compared with the moment the dialog opened. An import that ends meanwhile
  // must not change what the person typed.
  const before = untrack(() => new Map(game.fields.map((value) => [value.field, value])))
  const shown = (field: Field) => before.get(field)?.value ?? ''
  const original = (field: Field) => before.get(field)?.original ?? ''

  const key = untrack(() => keyOf(game.id))
  let draft = $state(
    drafts.get(key) ?? Object.fromEntries(fields.map((field) => [field, shown(field)])),
  )
  let tried = $state(false)
  let saving = $state(false)
  let asking = $state(false)
  let problem = $state.raw<string | null>(null)
  let form: HTMLFormElement

  /** What gets saved. The vault writes ranges of players with a hyphen. */
  function entered(field: Field): string {
    const value = draft[field]!.trim()
    return field === 'players' ? value.replace(/\s*[–-]\s*/, '-') : value
  }

  const changes = $derived.by((): DetailChanges => {
    const changes: DetailChanges = { set: {}, revert: [] }
    for (const field of fields) {
      const value = entered(field)
      if (value === shown(field).trim()) continue
      if (value === original(field)) changes.revert.push(field)
      else changes.set[field] = value || null
    }
    return changes
  })
  const changed = $derived(changes.revert.length > 0 || Object.keys(changes.set).length > 0)

  const errors = $derived.by(() => {
    const errors: Partial<Record<Field, string>> = {}
    if (!entered('title')) errors.title = text.editDetails.titleNeeded
    // A value the source wrote in its own way may stay.
    const typed = (field: Field) => (field in changes.set ? changes.set[field] : null)
    const date = typed('release_date')
    if (date && !isRealDate(date)) errors.release_date = text.editDetails.badDate
    const players = typed('players')
    if (players && !/^\d+(-\d+)?$/.test(players)) errors.players = text.editDetails.badPlayers
    return errors
  })

  const isOriginal = (field: Field) => entered(field) === original(field)
  function hint(field: Field): string | undefined {
    if (isOriginal(field)) return undefined
    const source = original(field)
      ? text.editDetails.original(original(field), before.get(field)?.source ?? null)
      : text.editDetails.noOriginal
    return entered(field) ? source : `${text.editDetails.cleared} ${source}`
  }

  function useOriginal(field: Field) {
    draft[field] = original(field)
    form.querySelector<HTMLElement>(`[name=${field}]`)?.focus()
  }

  async function save(event: SubmitEvent) {
    event.preventDefault()
    tried = true
    if (Object.keys(errors).length) {
      await tick()
      form.querySelector<HTMLElement>('[aria-invalid=true]')?.focus()
      return
    }
    if (!changed) return close()
    saving = true
    problem = null
    try {
      onsaved(await api.saveDetails(game.id, changes))
      close()
    } catch (error) {
      problem = errorText(error).text
      saving = false
    }
  }

  $effect(() => {
    if (changed) drafts.set(key, $state.snapshot(draft))
    else drafts.delete(key)
  })
  function close() {
    drafts.delete(key)
    onclose()
  }

  /** Every way out of the dialog goes through here, so that a draft is never lost without a
   *  question. `CloseQuestion` asks when the window closes. */
  function leave() {
    if (changed) asking = true
    else close()
  }
</script>

{#snippet back(field: Field)}
  {#if !isOriginal(field)}
    <div class="back">
      <Button
        kind="link"
        icon="undo"
        label={text.editDetails.useOriginalOf(text.fields[field])}
        onclick={() => useOriginal(field)}
      >
        {text.editDetails.useOriginal}
      </Button>
    </div>
  {/if}
{/snippet}

{#snippet line(field: Field)}
  <div class={['edit', { half: halves.includes(field) }]}>
    <TextField
      name={field}
      label={text.fields[field]}
      placeholder={field === 'title' && !shown('title') ? game.title : undefined}
      bind:value={draft[field]!}
      hint={hint(field)}
      error={tried ? errors[field] : undefined}
      list={field === 'genre' ? `${id}-genres` : undefined}
      autocomplete="off"
    />
    {@render back(field)}
  </div>
{/snippet}

<Dialog title={text.editDetails.title} width={600} onclose={leave}>
  <p class="source"><Icon name="shield" />{text.editDetails.intro(game.files[0]?.name)}</p>
  {#if problem}
    <Notice
      icon="missing"
      tone="bad"
      role="alert"
      title={text.editDetails.notSaved}
      text={problem}
    />
  {/if}
  <form class="grid" id="{id}-form" onsubmit={save} bind:this={form} novalidate>
    {#each first as field (field)}{@render line(field)}{/each}
    <datalist id="{id}-genres">
      {#each genreNames as genre (genre)}<option value={genre}></option>{/each}
    </datalist>
    <div class="edit">
      <label for="{id}-text">{text.fields.description}</label>
      <textarea
        id="{id}-text"
        name="description"
        rows="4"
        bind:value={draft.description}
        aria-describedby={hint('description') ? `${id}-hint` : undefined}></textarea>
      {#if hint('description')}
        <small id="{id}-hint" class="long">{hint('description')}</small>
      {/if}
      {@render back('description')}
    </div>
    <div class="more">
      <Disclosure label={text.editDetails.moreFields}>
        <div class="grid">
          {#each more as field (field)}{@render line(field)}{/each}
        </div>
      </Disclosure>
    </div>
  </form>
  {#snippet actions()}
    {#if fields.some((field) => !isOriginal(field))}
      <span class="reset">
        <Button
          kind="link"
          icon="undo"
          onclick={() => {
            for (const field of fields) draft[field] = original(field)
            form.querySelector('input')?.focus()
          }}
        >
          {text.editDetails.useAll}
        </Button>
      </span>
    {/if}
    <Button kind="plain" onclick={leave}>{text.common.cancel}</Button>
    <Button kind="primary" icon="check" type="submit" form="{id}-form" disabled={saving}>
      {text.editDetails.save}
    </Button>
  {/snippet}
</Dialog>

{#if asking}
  <Dialog title={text.editDetails.discardTitle} onclose={() => (asking = false)}>
    <p>{text.editDetails.discardText}</p>
    {#snippet actions()}
      <Button kind="plain" onclick={() => (asking = false)}>{text.editDetails.keep}</Button>
      <Button kind="primary" icon="remove" onclick={close}>{text.editDetails.discard}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .source {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 9px 11px;
    background: var(--bar);
    border-radius: var(--radius);
    font-size: 12px;
  }
  .source :global(svg) {
    color: var(--accent);
  }
  .reset {
    margin-right: auto;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 13px 16px;
    align-items: start;
  }
  .edit,
  .more {
    position: relative;
    grid-column: 1 / -1;
  }
  .edit > :global(.field) {
    margin: 0;
  }
  .edit :global(input[name='title']) {
    font-weight: 600;
    font-size: 15px;
  }
  .edit :global(input::placeholder) {
    color: var(--muted);
    font-weight: 400;
  }
  .more {
    border-top: 1px solid var(--line);
  }
  /* On the line of the label, after the field for the keyboard. */
  .back {
    position: absolute;
    top: -5px;
    right: 0;
  }
  .half {
    grid-column: auto;
  }
  label {
    display: block;
    margin-bottom: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  textarea {
    display: block;
    width: 100%;
    padding: 8px 11px;
    font: inherit;
    line-height: 1.5;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--field);
    border-radius: var(--radius);
    resize: vertical;
  }
  .long {
    display: block;
    max-height: 72px;
    margin-top: 6px;
    overflow-y: auto;
    white-space: pre-line;
  }
  @media (max-width: 540px) {
    .half {
      grid-column: 1 / -1;
    }
  }
</style>
