<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { arrive } from '../../lib/focus'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import type * as T from '../../lib/types'
  import type { CompareAnswer, CompareSide, ImportKind } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Tick from '../../parts/Tick.svelte'
  import Comparison from './Comparison.svelte'
  import Dock from './Dock.svelte'
  import { isMedia, kindName } from './rules'
  import { wizard } from './wizard.svelte'

  /** 5. Old and new side by side, for kinds with the rule "Ask me". Keys 1, 2 and 3 answer. */
  let { name }: { name: string } = $props()

  let at = $state(0)
  let same = $state(false)
  /** Taking the new one in place of a personal edit is asked about once more. */
  let replacing = $state<T.ImportQuestion | null>(null)
  onMount(async () => {
    await wizard.loadQuestions()
    at = Math.max(
      0,
      wizard.questions.findIndex((one) => !wizard.answerOf(one)),
    )
  })

  const questions = $derived(wizard.questions)
  const question = $derived(questions[Math.min(at, questions.length - 1)])
  const answered = $derived(questions.filter((one) => wizard.answerOf(one)).length)
  const kinds = $derived.by(() => {
    const kinds: { kind: ImportKind; first: number; all: number; done: number }[] = []
    questions.forEach((one, i) => {
      let entry = kinds.find((other) => other.kind === one.kind)
      if (!entry) kinds.push((entry = { kind: one.kind, first: i, all: 0, done: 0 }))
      entry.all++
      if (wizard.answerOf(one)) entry.done++
    })
    return kinds
  })
  const here = $derived(kinds.find((entry) => entry.kind === question?.kind))
  const picture = $derived(question ? isMedia(question.kind) : false)
  const answer = $derived(question && wizard.answerOf(question))
  /** Open questions of the same kind that one answer would settle. Own edits never. */
  const rest = $derived(
    question
      ? questions.filter(
          (one) =>
            one !== question &&
            one.kind === question.kind &&
            !one.edited &&
            !wizard.hasOwnAnswer(one),
        ).length
      : 0,
  )

  function choose(value: CompareAnswer) {
    if (!question) return
    if (question.edited && value === 'new' && answer !== 'new') replacing = question
    else give(value)
  }
  function give(value: CompareAnswer | null) {
    replacing = null
    wizard.answer(question!, value, same)
    same = false
    if (!value) {
      at = Math.min(questions.length - 1, at + 1)
      return
    }
    const open = questions.filter((one) => !wizard.answerOf(one))
    const next = open.find((one) => questions.indexOf(one) > at) ?? open[0]
    if (next) at = questions.indexOf(next)
  }
  const url = (side: CompareSide, mine: boolean) =>
    side.picture === null
      ? null
      : mine
        ? api.pictureUrl(side.picture, 'small')
        : api.sourcePictureUrl(wizard.plan!.scanId, side.picture)

  function onkeydown(event: KeyboardEvent) {
    if (!isFree(event) || !question) return
    const value = (
      { 1: 'mine', 2: 'new', 3: picture ? 'both' : undefined } as Record<
        string,
        CompareAnswer | undefined
      >
    )[event.key]
    const step = ({ ArrowRight: 1, ArrowLeft: -1 } as Record<string, number>)[event.key]
    if (value) choose(value)
    else if (step) at = Math.max(0, Math.min(questions.length - 1, at + step))
    else return
    event.preventDefault()
  }
</script>

<svelte:window {onkeydown} />

{#snippet side(value: 'mine' | 'new', content: CompareSide, label: string, from: string)}
  <button
    type="button"
    class="choice"
    aria-pressed={answer === value}
    onclick={() => choose(value)}
  >
    <span class="stand">
      {#if picture}
        {const address = $derived(url(content, value === 'mine'))}
        {#if address}<img src={address} alt="" />{:else}{text.import.empty}{/if}
      {:else}
        <span class="words">{content.text ?? text.import.empty}</span>
      {/if}
    </span>
    <span class="cap"><i class="dot"></i><span><b>{label}</b><small>{from}</small></span></span>
  </button>
{/snippet}

<section class="body">
  {#if question && here}
    <div>
      <h2 {@attach arrive}>{question.vaultGame.title}</h2>
      <p class="lead" role="status">
        {kindName(question.kind)} · {text.import.position(at - here.first + 1, here.all)}
      </p>
    </div>
    <Comparison label={text.import.kinds} {at}>
      {#snippet items()}
        {#each kinds as entry (entry.kind)}
          <button
            type="button"
            aria-current={entry === here ? 'true' : undefined}
            onclick={() => (at = entry.first)}
          >
            <span>{kindName(entry.kind)}</span>
            {#if entry.done === entry.all}
              <Icon name="check" />
            {:else}
              <em>{entry.done ? text.import.ofAll(entry.done, entry.all) : entry.all}</em>
            {/if}
          </button>
        {/each}
      {/snippet}
      <div class="who">
        <SystemMark system={question.vaultGame.system} />
        {#if question.edited}
          <span class="own"><Icon name="shield" />{text.import.personal}</span>
        {/if}
        <span class="push"></span>
        <Button
          kind="icon"
          icon="prev"
          label={text.import.previous}
          disabled={at === 0}
          onclick={() => (at = Math.max(0, at - 1))}
        />
        <Button
          kind="icon"
          icon="next"
          label={text.import.following}
          disabled={at >= questions.length - 1}
          onclick={() => (at = Math.min(questions.length - 1, at + 1))}
        />
      </div>
      <div class="pair">
        {@render side(
          'mine',
          question.mine,
          text.import.keepMine,
          question.edited ? text.import.editedByYou : text.import.inYourVault,
        )}
        {@render side('new', question.theirs, text.import.takeNew, text.import.from(name))}
      </div>
      <div class="under">
        {#if question.edited}
          <span class="warn">{text.import.ownEdit}</span>
        {:else if rest}
          <Tick
            label={text.import.sameAnswer(rest, kindName(question.kind))}
            checked={same}
            ontick={(on) => (same = on)}
          />
        {:else}
          <span></span>
        {/if}
        <span class="who">
          <Button kind="link" icon="clock" onclick={() => give(null)}>
            {text.import.decideLater}
          </Button>
          {#if picture}
            <Button icon="stack" aria-pressed={answer === 'both'} onclick={() => choose('both')}>
              {text.import.keepBoth}
            </Button>
          {/if}
        </span>
      </div>
      <p class="hint">
        <Icon name="shield" />
        {#if picture}{text.import.keepBothText}{/if}
        {text.import.deferredText}
      </p>
    </Comparison>
  {:else}
    <h2 {@attach arrive}>{text.import.nothingToCompare}</h2>
  {/if}
</section>
<Dock>
  {#snippet left()}
    <span class="muted" role="status">{text.import.answered(answered, questions.length)}</span>
  {/snippet}
  <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
  <Button kind="primary" icon="arrow" disabled={wizard.waiting} onclick={() => wizard.next()}>
    {answered < questions.length ? text.import.later : text.import.steps.summary}
  </Button>
</Dock>

{#if replacing}
  <Dialog title={text.import.replaceTitle} onclose={() => (replacing = null)}>
    <p>{text.import.replaceText(kindName(replacing.kind), replacing.vaultGame.title)}</p>
    {#snippet actions()}
      <Button onclick={() => (replacing = null)}>{text.import.keepMine}</Button>
      <Button kind="primary" onclick={() => give('new')}>{text.import.takeNew}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  em {
    font-style: normal;
    color: var(--muted);
    font-size: 12.5px;
  }
  .who {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .own,
  .hint {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }
  .own {
    color: var(--warn);
  }
  .hint {
    color: var(--muted);
  }
  .hint :global(svg) {
    color: var(--accent);
  }
  .push {
    flex: 1;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
    flex: 1 0 auto;
  }
  .choice {
    display: flex;
    flex-direction: column;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--bg);
    text-align: left;
  }
  .choice[aria-pressed='true'] {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .stand {
    flex: 1 0 auto;
    display: grid;
    place-items: center;
    min-height: 150px;
    padding: 14px;
    background: var(--bar);
    color: var(--muted);
  }
  .words {
    font-size: 14px;
    color: var(--text);
    text-align: center;
  }
  img {
    max-width: 100%;
    max-height: 180px;
    border-radius: 4px;
  }
  .cap {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 9px 13px;
    border-top: 1px solid var(--line);
  }
  .cap b,
  .cap small {
    display: block;
  }
  .dot {
    width: 16px;
    height: 16px;
    border: 1px solid var(--muted);
    border-radius: 50%;
    flex: none;
  }
  [aria-pressed='true'] .dot {
    border: 5px solid var(--accent);
  }
  .under {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    min-height: 34px;
  }
  .warn {
    color: var(--warn);
  }
  @media (max-width: 520px) {
    .pair {
      grid-template-columns: 1fr;
    }
  }
</style>
