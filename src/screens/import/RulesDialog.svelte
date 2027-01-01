<script lang="ts" module>
  import { text } from '../../lib/text'
  import type { ImportChoices, ImportKind, KindRule } from '../../lib/types'

  export const isMedia = (kind: ImportKind) => kind in text.media
  export const kindName = (kind: ImportKind): string =>
    isMedia(kind)
      ? text.media[kind as keyof typeof text.media]
      : text.fields[kind as keyof typeof text.fields]

  /** "Fill gaps only", or "Only video" when a rule per kind takes one or two kinds. */
  export function ruleName(choices: ImportChoices, kinds: ImportKind[] = []): string {
    if (choices.rule !== 'per_kind') return text.import.rules[choices.rule]
    const taken = kinds.filter((kind) => (choices.kinds[kind] ?? 'fill') !== 'skip')
    return taken.length && taken.length < 3
      ? text.import.onlyKinds(...taken.map((kind) => kindName(kind).toLowerCase()))
      : text.import.rules.per_kind
  }
</script>

<script lang="ts">
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import { wizard } from './wizard.svelte'

  /** If I already have a game: one rule for all, or one for each kind. */
  let { onclose }: { onclose: () => void } = $props()

  const choices = $derived(wizard.choices!)
  const kinds = $derived(wizard.plan!.kinds)
  let page = $state<'media' | 'details'>('media')
  const shown = $derived(kinds.filter(({ kind }) => isMedia(kind) === (page === 'media')))
  const positions = $derived(
    (['skip', 'fill', 'beside', 'overwrite', 'ask'] as const).filter(
      (rule) => rule !== 'beside' || page === 'media',
    ),
  )
  const ruleOf = (kind: ImportKind): KindRule => choices.kinds[kind] ?? 'fill'
  const common = $derived.by(() => {
    const rules = new Set(shown.map(({ kind }) => ruleOf(kind)))
    return rules.size === 1 ? [...rules][0]! : null
  })

  function perKind() {
    const rule = choices.rule === 'per_kind' ? 'fill' : choices.rule
    const all: Partial<Record<ImportKind, KindRule>> = Object.fromEntries(
      kinds.map(({ kind }) => [kind, rule]),
    )
    if (!choices.includeVideos) all.video = 'skip'
    void wizard.update({ rule: 'per_kind', kinds: all, includeVideos: true })
  }
  function set(list: ImportKind[], rule: KindRule) {
    const next = { ...choices.kinds }
    for (const kind of list) next[kind] = rule
    void wizard.update({ kinds: next })
  }
</script>

{#snippet cells(label: string, list: ImportKind[], value: KindRule | null)}
  {#each positions as rule (rule)}
    <td>
      <label>
        <input
          type="radio"
          name={label}
          aria-label="{label}: {text.import.positions[rule]}"
          checked={value === rule}
          onchange={() => set(list, rule)}
        />
      </label>
    </td>
  {/each}
{/snippet}

<Dialog title={text.import.rulesTitle} wide {onclose}>
  {#if choices.rule !== 'per_kind'}
    <div class="ways" role="radiogroup" aria-label={text.import.ruleLine}>
      {#each ['fill', 'overwrite', 'ask'] as const as rule (rule)}
        <label class={['way', { chosen: choices.rule === rule }]}>
          <input
            type="radio"
            name="rule"
            checked={choices.rule === rule}
            onchange={() => wizard.update({ rule, kinds: {} })}
          />
          <b>{text.import.rules[rule]}</b>
          <small>{text.import.rulesText[rule]}</small>
        </label>
      {/each}
    </div>
  {:else}
    <div class="tabs" role="group" aria-label={text.import.kinds}>
      {#each ['media', 'details'] as const as id (id)}
        <button type="button" aria-pressed={page === id} onclick={() => (page = id)}>
          {text.import.kindPages[id]}
        </button>
      {/each}
    </div>
    <table>
      <thead>
        <tr>
          <th><span class="sr-only">{text.import.kindPages[page]}</span></th>
          {#each positions as rule (rule)}<th scope="col">{text.import.positions[rule]}</th>{/each}
        </tr>
      </thead>
      <tbody>
        <tr class="all">
          <th scope="row">{page === 'media' ? text.import.allMedia : text.import.allDetails}</th>
          {@render cells(
            page === 'media' ? text.import.allMedia : text.import.allDetails,
            shown.map(({ kind }) => kind),
            common,
          )}
        </tr>
        {#each shown as { kind, differ } (kind)}
          <tr>
            <th scope="row">
              {kindName(kind)}
              {#if differ}<small>{text.import.differ(differ)}</small>{/if}
            </th>
            {@render cells(kindName(kind), [kind], ruleOf(kind))}
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <p class="keep">
    <Icon name="shield" />
    {text.import.keep}
    {#if choices.rule === 'per_kind' && choices.route !== 'media'}{text.import.skipNote}{/if}
  </p>
  {#snippet actions()}
    {#if choices.rule === 'per_kind'}
      <Button
        onclick={() =>
          wizard.update({ rule: 'fill', kinds: {}, includeVideos: choices.kinds.video !== 'skip' })}
      >
        {text.import.oneRule}
      </Button>
    {:else}
      <Button onclick={perKind}>{text.import.perKind}</Button>
    {/if}
    <Button kind="primary" onclick={onclose}>{text.import.done}</Button>
  {/snippet}
</Dialog>

<style>
  .ways {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 10px;
    margin-top: 16px;
  }
  .way {
    display: grid;
    gap: 3px;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .way.chosen {
    border-color: var(--accent);
    background: var(--tint);
  }
  .way input {
    margin: 0 0 6px;
    accent-color: var(--accent);
  }
  .tabs {
    display: inline-flex;
    margin-top: 14px;
    padding: 2px;
    background: var(--soft);
    border-radius: var(--radius);
  }
  .tabs button {
    min-height: var(--compact);
    padding: 0 14px;
    color: var(--muted);
  }
  .tabs [aria-pressed='true'] {
    background: var(--raised);
    color: var(--text);
  }
  table {
    width: 100%;
    margin-top: 12px;
    border-collapse: collapse;
  }
  th {
    font-weight: 550;
    text-align: left;
  }
  thead th {
    position: sticky;
    top: 0;
    background: var(--raised);
    font-size: 12px;
    color: var(--muted);
    text-align: center;
    padding-block: 6px;
    border-bottom: 1px solid var(--line);
  }
  tbody tr:hover {
    background: var(--bar);
  }
  tbody th {
    padding-right: 8px;
    height: var(--control);
  }
  tbody th small {
    margin-left: 7px;
    font-weight: 400;
  }
  td label {
    display: grid;
    place-items: center;
    min-height: var(--compact);
    cursor: pointer;
    border-radius: var(--radius);
  }
  td label:has(input:checked) {
    background: var(--tint);
  }
  .all :is(th, td) {
    border-bottom: 1px solid var(--line);
    height: 40px;
  }
  td input {
    accent-color: var(--accent);
  }
  .keep {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-top: 16px;
  }
</style>
