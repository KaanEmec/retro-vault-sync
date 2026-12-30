<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { arrive } from '../../lib/focus'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import type { CompareAnswer, CompareSide, ImportKind } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import Tick from '../../parts/Tick.svelte'
  import Dock from './Dock.svelte'
  import { kindName } from './RulesDialog.svelte'
  import { wizard } from './wizard.svelte'

  /** 5. Old and new side by side, for kinds with the rule "Ask me". Keys 1, 2 and 3 answer. */
  let { name }: { name: string } = $props()

  let at = $state(0)
  let same = $state(false)
  onMount(() => void wizard.loadQuestions())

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
  const picture = $derived(
    question ? question.mine.text === null && question.theirs.text === null : false,
  )
  const answer = $derived(question && wizard.answerOf(question))
  /** Open questions of the same kind that one answer would settle. Own edits never. */
  const rest = $derived(
    question
      ? questions.filter(
          (one) =>
            one !== question &&
            one.kind === question.kind &&
            !one.edited &&
            !wizard.choices!.answers.some(
              (given) => given.game === one.game && given.kind === one.kind,
            ),
        ).length
      : 0,
  )

  function choose(value: CompareAnswer) {
    if (!question) return
    wizard.answer(question, value, same)
    same = false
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
    aria-pressed={answer === value || answer === 'both'}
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
    <h2 {@attach arrive}>{text.import.which(kindName(question.kind))}</h2>
    <div class="panes">
      <nav aria-label={text.import.kinds}>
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
      </nav>
      <div class="detail">
        <div class="who">
          <SystemMark system={question.vaultGame.system} />
          <b>{question.vaultGame.title}</b>
          <span class="push"></span>
          <span class="muted" role="status">
            {text.import.position(at - here.first + 1, here.all)}
          </span>
          <Button
            kind="icon"
            icon="prev"
            label={text.import.previous}
            onclick={() => (at = Math.max(0, at - 1))}
          />
          <Button
            kind="icon"
            icon="next"
            label={text.import.following}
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
          {#if picture}
            <Button icon="stack" aria-pressed={answer === 'both'} onclick={() => choose('both')}>
              {text.import.keepBoth}
            </Button>
          {/if}
        </div>
      </div>
    </div>
  {:else}
    <h2 {@attach arrive}>{text.import.nothingToCompare}</h2>
  {/if}
</section>
<Dock>
  {#snippet left()}
    <span class="muted" role="status">{text.import.answered(answered, questions.length)}</span>
  {/snippet}
  <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
  <Button kind="primary" onclick={() => wizard.next()}>
    {answered < questions.length ? text.import.later : text.import.next}
  </Button>
</Dock>

<style>
  .panes {
    display: grid;
    grid-template-columns: 210px minmax(0, 1fr);
    flex: 1 1 300px !important;
    min-height: 330px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--raised);
    overflow: hidden;
  }
  nav {
    padding: 6px;
    overflow: auto;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 31px;
    padding: 0 10px;
    text-align: left;
  }
  nav span {
    flex: 1;
  }
  nav em {
    font-style: normal;
    color: var(--muted);
    font-size: 12.5px;
  }
  nav [aria-current] {
    background: var(--tint);
    color: var(--accent);
    font-weight: 600;
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px 20px 16px;
    overflow: auto;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .push {
    flex: 1;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
    flex: 1;
  }
  .choice {
    display: flex;
    flex-direction: column;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    overflow: hidden;
    background: var(--bg);
    text-align: left;
  }
  .choice[aria-pressed='true'] {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .stand {
    flex: 1;
    display: grid;
    place-items: center;
    min-height: 150px;
    padding: 14px;
    background: var(--bar);
    color: var(--muted);
  }
  .words {
    font-size: 16px;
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
  @container stage (max-width: 760px) {
    .panes {
      grid-template-columns: 1fr;
      grid-template-rows: 112px 1fr;
    }
    .pair {
      grid-template-columns: 1fr;
    }
  }
</style>
