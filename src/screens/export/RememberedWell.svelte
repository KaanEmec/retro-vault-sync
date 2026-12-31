<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Remembered } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import { appsOf, choiceOf, placeOf } from './remembered'
  import { task } from './task.svelte'

  /** The chosen remembered destination: what it is, what waits, and its update. */
  let { one }: { one: Remembered } = $props()
  const words = text.remembered
  const counts = $derived(words.counts(one.waiting))
  const card = $derived(task.placeName(one.path))
</script>

<aside class="well">
  <div class="kicker">{words.wellKicker}</div>
  <h3>{one.name}</h3>
  <p>{placeOf(one)}</p>
  <Info name={one.apps.length > 1 ? words.apps : words.app} value={appsOf(one)} />
  <Info name={words.games} value={choiceOf(one)} />
  <Info name={words.lastUpdate} value={dateTime(one.exportedAt)} />
  <Info name={words.waitingName} value={counts || words.nothing} />
  <!-- Before the buttons, so that it is read before a button that can't be chosen. -->
  {#if one.card === 'away'}
    <Notice icon="drive" tone="warn" title={words.awayTitle(card)} text={words.awayText(one.name)}>
      <Button kind="link" onclick={() => (task.dialog = 'move')}>{words.elsewhere}</Button>
    </Notice>
  {:else if one.card === 'no_record'}
    <Notice
      icon="sd"
      tone="warn"
      title={words.noRecordTitle(card)}
      text={words.noRecordText(card, one.name)}
    >
      <Button kind="link" onclick={() => (task.dialog = 'move')}>{words.elsewhere}</Button>
    </Notice>
  {:else if one.card === 'no_mark'}
    <Notice
      icon="sd"
      tone="warn"
      title={words.noMarkTitle}
      text={words.noMarkText(card, one.name)}
    />
  {:else if one.card === 'other_mark' || one.card === 'other_drive'}
    <Notice
      icon="warn"
      tone="warn"
      title={one.card === 'other_mark'
        ? words.otherMarkTitle(card, one.name)
        : words.otherDriveTitle(one.name)}
      text={words.otherMarkText}
    />
  {:else if !counts}
    <Notice
      icon="verified"
      tone="good"
      title={words.nothingToWrite}
      text={words.nothingToWriteText(one.name)}
    />
  {/if}
  {#if one.apps.length > 1}<p><small>{words.shared}</small></p>{/if}
  {#if app.selected.size}<p><small>{words.ownGames}</small></p>{/if}
  <div class="actions">
    <Button kind="link" onclick={() => (task.dialog = 'forget')}>{words.forget}</Button>
    {#if one.card === 'ready'}
      <Button kind="link" onclick={() => task.exportOtherApp()}>{words.otherApp}</Button>
    {/if}
    {#if one.card === 'no_mark'}
      <Button kind="primary" icon="arrow" onclick={() => task.exportOnce()}>
        {words.exportOnce}
      </Button>
    {:else}
      <Button
        kind="primary"
        icon="arrow"
        disabled={one.card === 'away' || one.card === 'no_record'}
        onclick={() => task.reviewUpdate()}
      >
        {words.reviewUpdate}
      </Button>
    {/if}
  </div>
</aside>
