<script lang="ts">
  import { date } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { FieldValue, GameDetails } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'
  import Disclosure from './Disclosure.svelte'
  import { coreFields, fieldText } from './values'

  let { game }: { game: GameDetails } = $props()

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
    const groups = new Map<string, { name: string; value: string }[]>()
    const add = (source: string, name: string, value: string) =>
      groups.set(source, [...(groups.get(source) ?? []), { name, value }])
    for (const { field, value, edited, source, provided } of game.fields) {
      if (value === null || coreFields.includes(field) || inHead.includes(field)) continue
      const database = provided && text.details.providedBy(provided.by, null)
      const from = edited ? text.details.yourEdits : (source ?? database ?? text.details.noSource)
      add(from, text.fields[field], fieldText(field, value))
    }
    for (const { name, value, source } of game.otherFields) add(source, name, value)
    return [...groups]
  })

  const missing = ({ edited }: FieldValue) => (edited ? text.details.cleared : text.common.missing)
</script>

<section>
  <div class="kicker between">
    <h4>{text.details.metadata}</h4>
    <span>{text.details.filled(core.filter(({ value }) => value).length, core.length)}</span>
  </div>
  <dl>
    {#each core as detail (detail.field)}
      <div>
        <dt class={{ present: detail.value }}>
          <Icon name={detail.value ? 'check' : 'dash'} size={14} />
          {text.fields[detail.field]}
          {#if detail.edited}
            <span title={text.vault.edited}><Icon name="edit" size={11} /></span>
          {/if}
        </dt>
        <dd>
          {#if detail.value}
            <b>{fieldText(detail.field, detail.value)}</b>
            {#if detail.provided && !detail.edited}
              <small>
                {text.details.providedBy(
                  detail.provided.by,
                  detail.provided.at ? date(detail.provided.at) : null,
                )}
              </small>
            {/if}
          {:else}
            <small>{missing(detail)}</small>
          {/if}
        </dd>
      </div>
    {/each}
  </dl>
  {#if others.length}
    <div class="more">
      <Disclosure label={text.details.moreDetails}>
        {#each others as [source, details] (source)}
          <small class="source">{source}</small>
          <dl>
            {#each details as { name, value }, i (i)}
              <div class={{ long: value.length > 60 }}>
                <dt>{name}</dt>
                <dd>{value}</dd>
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
  dl > div {
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 23px;
    font-size: 12px;
    color: var(--muted);
  }
  dt {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  dt > :global(svg) {
    opacity: 0.8;
  }
  .present > :global(svg:first-child) {
    color: var(--good);
    opacity: 1;
  }
  dd {
    margin: 0 0 0 auto;
    color: var(--text);
    text-align: right;
  }
  b {
    font-weight: 510;
  }
  dd small {
    font-style: italic;
  }
  b + small {
    display: block;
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
