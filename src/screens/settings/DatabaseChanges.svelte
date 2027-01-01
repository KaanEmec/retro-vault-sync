<script lang="ts">
  import { text } from '../../lib/text'
  import type { DatabaseChange } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** The games that a changed database would match differently. Each one is ticked, so that
   *  one press changes all (D-104). Closing the dialog changes nothing and asks again later. */
  let {
    changes,
    database = null,
    onchange,
    onkeep,
    onclose,
  }: {
    changes: DatabaseChange[]
    /** The database and version that changed, when it is known. */
    database?: string | null
    onchange: (change: number[], keep: number[]) => void
    onkeep: () => void
    onclose: () => void
  } = $props()

  const words = text.gameDatabase
  // Ticked once, when the dialog opens: only matches that the person didn't choose (D-104).
  // svelte-ignore state_referenced_locally
  let ticked = $state(changes.filter((one) => !one.chosen).map((one) => one.questionId))
  const keep = $derived(
    changes.map((change) => change.questionId).filter((id) => !ticked.includes(id)),
  )
</script>

<Dialog title={words.changesTitle(changes.length)} width={640} {onclose}>
  <p>{words.changesText(database)}</p>
  <ul aria-label={words.changesTitle(changes.length)}>
    {#each changes as change (change.questionId)}
      <li>
        <Tick
          bare
          label={words.changeTick(change.game.title, change.after)}
          checked={ticked.includes(change.questionId)}
          ontick={(on) =>
            (ticked = on
              ? [...ticked, change.questionId]
              : ticked.filter((id) => id !== change.questionId))}
        />
        <span>
          <b>{change.game.title}</b>
          <small>{change.now ? words.now(change.now) : words.unmatched(change.file)}</small>
          <small>{words.after(change.after, change.title, change.edited)}</small>
          {#if change.chosen}<small>{words.chosen}</small>{/if}
        </span>
      </li>
    {/each}
  </ul>
  <small>{words.changesNote}</small>
  {#snippet actions()}
    <Button kind="plain" onclick={onkeep}>{words.keepAll}</Button>
    <Button
      kind="primary"
      icon="check"
      disabled={!ticked.length}
      onclick={() => onchange(ticked, keep)}
    >
      {words.change(ticked.length)}
    </Button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0 0 8px;
  }
  ul {
    margin: 0 0 10px;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding-block: 10px;
    border-bottom: 1px solid var(--line);
  }
  span {
    display: grid;
    gap: 2px;
  }
  small {
    color: var(--muted);
  }
</style>
