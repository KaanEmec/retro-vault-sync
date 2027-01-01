<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { date } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Field, FieldValue, GameDetails } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'
  import Disclosure from './Disclosure.svelte'
  import { pickedOf } from './picked.svelte'
  import ValueChoices from './ValueChoices.svelte'
  import { coreFields, fieldText } from './values'

  let { game }: { game: GameDetails } = $props()

  /** Details with more than one value, and the one whose values are open (J22.8). */
  let counts = $state.raw<Partial<Record<Field, number>>>({})
  let open = $state<Field | null>(null)
  $effect(() => {
    let current = true
    api.valueCounts(game.id).then(
      (found) => current && (counts = found),
      (error) => current && app.fail(error),
    )
    return () => (current = false)
  })

  const core = $derived(
    coreFields.map(
      (field) =>
        game.fields.find((value) => value.field === field) ?? {
          field,
          value: null,
          original: null,
          edited: false,
          source: null,
        },
    ),
  )
  /** Shown at the top of the panel already. */
  const inHead = ['title', 'region', 'favorite']

  /** The other details by the library or database they came from, fields without a known name
   *  included. */
  const others = $derived.by(() => {
    const groups = new Map<string, { name: string; value: string; field?: Field }[]>()
    const add = (source: string, name: string, value: string, field?: Field) =>
      groups.set(source, [...(groups.get(source) ?? []), { name, value, field }])
    for (const { field, value, edited, source, provided, takenFrom } of game.fields) {
      if (value === null || coreFields.includes(field) || inHead.includes(field)) continue
      const database = provided && text.details.providedBy(provided.by, null)
      const own = takenFrom ? text.details.takenFrom(takenFrom) : text.details.yourEdits
      const from = edited ? own : (source ?? database ?? text.details.noSource)
      add(from, text.fields[field], fieldText(field, value), field)
    }
    for (const { name, value, source } of game.otherFields) add(source, name, value)
    return [...groups]
  })

  /** Where a shown value came from: what the person took or wrote, the site or database that
   *  gave it, or the library. */
  function from({ edited, takenFrom, provided, source }: FieldValue): string | null {
    if (takenFrom) return text.details.takenFrom(takenFrom)
    if (edited) return text.details.yourEdits
    if (provided) {
      return text.details.providedBy(provided.by, provided.at ? date(provided.at) : null)
    }
    return source && text.details.providedBy(source, null)
  }

  const missing = ({ edited }: FieldValue) => (edited ? text.details.cleared : text.common.missing)
</script>

{#snippet values(field: Field)}
  {const all = $derived(counts[field] ?? 0)}
  <!-- With one value left, a removal can still be undone there. -->
  {const label = $derived(
    all > 1
      ? text.choose.open(text.fields[field], all)
      : text.choose.openRemoved(text.fields[field]),
  )}
  {#if all > 1 || pickedOf(game.id, { of: 'detail', name: field }).last}
    <button
      type="button"
      class="count"
      aria-expanded={open === field}
      aria-label={label}
      title={label}
      onclick={() => (open = open === field ? null : field)}
    >
      <Icon name={all > 1 ? 'stack' : 'undo'} size={12} />{all > 1 ? all : ''}
    </button>
  {/if}
{/snippet}

<section>
  <div class="kicker between">
    <h4>{text.details.metadata}</h4>
    <span>{text.details.filled(core.filter(({ value }) => value).length, core.length)}</span>
  </div>
  <dl>
    {#each core as detail (detail.field)}
      <div>
        <dt>
          {text.fields[detail.field]}
          {#if detail.edited}
            <span title={text.vault.edited}><Icon name="edit" size={11} /></span>
          {/if}
        </dt>
        <dd>
          {#if detail.value}
            <b>{fieldText(detail.field, detail.value)}</b>
          {:else}
            <small>{missing(detail)}</small>
          {/if}
          {@render values(detail.field)}
          {const origin = $derived(detail.value && from(detail))}
          {#if origin}<small class="origin">{origin}</small>{/if}
        </dd>
        {#if open === detail.field}
          <dd class="choose"><ValueChoices {game} field={detail.field} /></dd>
        {/if}
      </div>
    {/each}
  </dl>
  {#if others.length}
    <div class="more">
      <Disclosure label={text.details.moreDetails}>
        {#each others as [source, details] (source)}
          <small class="source">{source}</small>
          <dl>
            {#each details as { name, value, field }, i (i)}
              <div class={{ long: value.length > 60 }}>
                <dt>
                  {name}{#if field}{@render values(field)}{/if}
                </dt>
                {#if field && open === field}
                  <dd class="choose"><ValueChoices {game} {field} /></dd>
                {:else}
                  <dd>{value}</dd>
                {/if}
              </div>
            {/each}
          </dl>
        {/each}
      </Disclosure>
    </div>
  {/if}
</section>

<style>
  dl {
    margin: 0;
  }
  section {
    padding-bottom: 10px;
  }
  dl > div {
    display: grid;
    grid-template-columns: minmax(0, 32%) minmax(0, 1fr);
    align-items: start;
    gap: 5px 8px;
    padding-block: 6px;
    font-size: 12px;
    color: var(--muted);
  }
  dl > div + div {
    border-top: 1px solid color-mix(in srgb, var(--line) 68%, transparent);
  }
  dt {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  dd {
    margin: 0;
    color: var(--text);
  }
  section > dl dd:not(.choose) {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: start;
  }
  b {
    font-size: 13px;
    font-weight: 560;
  }
  dd small {
    font-size: 11px;
  }
  dd .count {
    margin-inline-start: 5px;
  }
  .origin {
    display: block;
    grid-column: 1 / -1;
    color: var(--muted);
  }
  .more {
    margin-bottom: -10px;
  }
  .source {
    display: block;
    margin: 9px 0 3px;
  }
  .source:first-child {
    margin-top: 0;
  }
  .count {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 5px;
    border: 1px solid var(--line);
    min-height: 22px;
    border-radius: var(--radius);
    font-size: 11px;
    color: var(--accent);
  }
  .count[aria-expanded='true'] {
    background: var(--accent);
    color: var(--on-accent);
  }
  dd.choose {
    grid-column: 1 / -1;
    margin: 0;
    text-align: left;
  }
  .long {
    display: block;
    margin-block: 6px;
  }
  .long dd {
    margin-top: 2px;
    text-align: left;
    line-height: 1.5;
    white-space: pre-line;
  }
</style>
