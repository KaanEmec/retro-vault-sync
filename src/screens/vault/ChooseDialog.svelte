<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { AlternativeKind, ChoiceCounts, ChoiceOption } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Info from '../../parts/Info.svelte'
  import Select from '../../parts/Select.svelte'
  import { list } from './list.svelte'

  /** For ticked games: use the picture or value from one library or region wherever a game has
   *  one (J22.8). Nothing is removed. It counts first and leaves the games where the person chose
   *  one themselves (D-121). */
  let { gameIds, onclose }: { gameIds: number[]; onclose: () => void } = $props()

  const kinds: AlternativeKind[] = [
    { of: 'media', name: 'cover' },
    { of: 'media', name: 'screenshot' },
    ...(['description', 'developer', 'publisher', 'genre', 'release_date'] as const).map(
      (name) => ({ of: 'detail', name }) as const,
    ),
  ]
  const kindName = (kind: AlternativeKind) =>
    kind.of === 'media' ? text.media[kind.name] : text.fields[kind.name]

  let at = $state(0)
  const kind = $derived(kinds[at]!)
  let options = $state.raw<ChoiceOption[] | null>(null)
  let among = $state(0)
  let counts = $state.raw<ChoiceCounts | null>(null)
  const fail = (error: unknown) => {
    onclose()
    app.fail(error)
  }

  $effect(() => {
    let current = true
    options = counts = null
    among = 0
    api.choiceOptions(gameIds, kind).then((found) => current && (options = found), fail)
    return () => (current = false)
  })
  const option = $derived(options?.[among])
  $effect(() => {
    let current = true
    counts = null
    if (option) {
      api
        .previewChoice(gameIds, kind, option.among)
        .then((found) => current && (counts = found), fail)
    }
    return () => (current = false)
  })

  const optionName = ({ among, name }: ChoiceOption) =>
    'region' in among ? text.choose.region(among.region) : name

  function apply() {
    if (!option || !counts) return
    const { own, none } = counts
    const said = text.choose.applied(changes, kindName(kind), optionName(option))
    const work = api.applyChoice(gameIds, kind, option.among)
    // The vault shows what it did, with Undo.
    void list.change(work, [said, text.choose.unchanged(own, none)].filter(Boolean).join(' '))
    onclose()
  }

  const changes = $derived(counts?.changes.length ?? 0)
</script>

<Dialog title={text.choose.title(gameIds.length)} {onclose}>
  <p>{text.choose.intro}</p>
  <div class="pick">
    <Select
      titled
      label={text.choose.kind}
      value={at}
      options={kinds.map((kind, i) => ({ value: i, label: kindName(kind) }))}
      onchoose={(i) => (at = i)}
    />
    {#if options?.length}
      <Select
        titled
        label={text.choose.from}
        value={among}
        options={options.map((option, i) => ({ value: i, label: optionName(option) }))}
        onchoose={(i) => (among = i)}
      />
    {/if}
  </div>
  {#if options && !options.length}
    <p>{text.choose.nothing(kindName(kind))}</p>
  {:else if counts}
    <div class="counts">
      <Info
        name={text.choose.changes}
        value={changes
          ? text.choose.named(
              changes,
              counts.changes
                .slice(0, 3)
                .map((game) => game.title)
                .join(', '),
              Math.max(changes - 3, 0),
            )
          : text.choose.noChanges}
      />
      {#if counts.already}<Info
          name={text.choose.already}
          value={text.choose.games(counts.already)}
        />{/if}
      {#if counts.own}<Info name={text.choose.own} value={text.choose.games(counts.own)} />{/if}
      {#if counts.none}<Info name={text.choose.none} value={text.choose.games(counts.none)} />{/if}
    </div>
  {/if}
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button kind="primary" icon="check" disabled={!changes} onclick={apply}>
      {text.choose.apply(changes)}
    </Button>
  {/snippet}
</Dialog>

<style>
  .pick {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .counts {
    margin-top: 12px;
  }
</style>
