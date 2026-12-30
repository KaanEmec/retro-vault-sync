<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app, type Place } from '../../lib/app.svelte'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Answer, Attention, LocateTarget, Problem, Question } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import CheckFiles from '../../parts/CheckFiles.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Locate from '../../parts/Locate.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Tick from '../../parts/Tick.svelte'
  import CompareFile from './CompareFile.svelte'
  import CompareQuestion from './CompareQuestion.svelte'
  import ProblemRow from './ProblemRow.svelte'
  import QuestionRow from './QuestionRow.svelte'

  let { place }: { place: Extract<Place, { name: 'attention' }> } = $props()
  const t = text.attention

  let data = $state.raw<Attention | null>(null)
  let showIgnored = $state(false)
  let locating = $state.raw<LocateTarget | null>(null)
  let comparing = $state.raw<Problem | null>(null)
  let reviewing = $state.raw<Question | null>(null)
  /** How many rows of a list are drawn. Thousands of files can be missing at once. */
  const PAGE = 100
  let drawn = $state<Record<string, number>>({})
  const first = <I,>(list: string, items: I[]) => items.slice(0, drawn[list] ?? PAGE)
  /** The place whose one item has been on screen, to go back once it is answered. */
  let seen: Place | null = null
  let asked = 0

  /** The one item a game sent the person here for. Ids of questions are numbers. */
  const isItem = (item: Problem | Question) => String(item.id) === place.item
  const one = $derived(
    data !== null &&
      place.item !== undefined &&
      [...data.problems, ...data.questions.flatMap((group) => group.questions)].some(isItem),
  )
  const visible = (item: Problem | Question) => (one ? isItem(item) : showIgnored || !item.ignored)
  const problems = $derived(data?.problems.filter(visible) ?? [])
  const groups = $derived(
    (data?.questions ?? [])
      .map((group) => ({ ...group, questions: group.questions.filter(visible) }))
      .filter((group) => group.questions.length),
  )
  const clean = $derived(data !== null && !data.problems.length && !data.questions.length)
  const unchecked = $derived(data?.lastCheck?.unchecked ?? 0)

  $effect(() => {
    // The summary is new after every change of the library.
    void app.summary
    const include = showIgnored || place.item !== undefined
    const here = place
    untrack(() => void load(here, include))
  })

  async function load(here: Place, include: boolean) {
    const question = ++asked
    try {
      const answer = await api.attention(include)
      if (question !== asked || app.place !== here) return
      data = answer
      const all = [...answer.problems, ...answer.questions.flatMap((group) => group.questions)]
      // Solving or ignoring the one item ends the visit from a game.
      if (all.some((item) => isItem(item) && !item.ignored)) seen = here
      else if (seen === here) app.back()
    } catch (error) {
      app.fail(error, () => load(here, include))
    }
  }

  async function run(command: () => Promise<void>) {
    comparing = reviewing = null
    try {
      await command()
    } catch (error) {
      app.fail(error)
    }
  }
  const problem = (id: string, answer: Answer) => run(() => api.answerProblem(id, answer))
  const answer = (questions: Question[], answer: Answer, gameId?: number) =>
    run(() =>
      api.answerQuestions(
        questions.map((question) => question.id),
        answer,
        gameId,
      ),
    )
  const open = (questions: Question[]) => questions.filter((question) => !question.ignored)

  function fix(item: Problem) {
    if (item.kind === 'missing') locating = item.locate
    else comparing = item
  }
</script>

{#snippet more(list: string, total: number)}
  {const now = $derived(drawn[list] ?? PAGE)}
  {#if total > now}
    <Button kind="link" onclick={() => (drawn[list] = now + PAGE)}>
      {t.showMore(Math.min(PAGE, total - now), total)}
    </Button>
  {/if}
{/snippet}

<div class="page">
  <div class="heading">
    <div>
      <h2>{t.title}</h2>
      <p>{t.intro}</p>
    </div>
    <CheckFiles ondone={() => load(place, showIgnored)} />
  </div>

  {#if data}
    <div class="between">
      {#if one}
        <Button kind="link" icon="prev" onclick={() => app.back()}>{t.backToGame}</Button>
        <Button kind="link" onclick={() => app.go({ name: 'attention' })}>{t.showAll}</Button>
      {:else}
        <Tick
          label={t.showIgnored(data.ignored)}
          checked={showIgnored}
          ontick={(ticked) => (showIgnored = ticked)}
        />
      {/if}
      {#if data.canUndo}
        <Button kind="link" icon="undo" onclick={() => run(() => api.undoAnswers())}>
          {t.undo}
        </Button>
      {/if}
    </div>

    {#if data.lastCheck}
      <Notice
        icon={unchecked ? 'warn' : 'clock'}
        tone={unchecked ? 'warn' : 'plain'}
        role="status"
        title={text.check.last(dateTime(data.lastCheck.finishedAt))}
        text={text.check.result(data.lastCheck)}
      />
    {/if}

    {#if clean && !data.ignored && !unchecked}
      <div class="blank">
        <Icon name="verified" size={27} />
        <b role="status">{t.inOrder}</b>
        <p>{t.inOrderText}</p>
      </div>
    {:else}
      {#if clean && data.ignored}
        <Notice icon="dash" title={t.onlyIgnored(data.ignored)} />
      {/if}
      <section class="part" aria-label={t.problemsTitle}>
        <h3 class="kicker">{t.problems(problems.filter((item) => !item.ignored).length)}</h3>
        {#if problems.length}
          <ul>
            {#each first('problems', problems) as item (item.id)}
              <ProblemRow
                problem={item}
                onfix={() => fix(item)}
                onignore={() => problem(item.id, item.ignored ? 'restore' : 'ignore')}
              />
            {/each}
          </ul>
          {@render more('problems', problems.length)}
        {:else}
          <p>{t.noProblems}</p>
        {/if}
      </section>

      <section class="part" aria-label={t.questionsTitle}>
        <h3 class="kicker">{t.questionsTitle}</h3>
        {#each groups as group (group.id)}
          {const words = $derived(t.groups[group.kind])}
          <section aria-label={words.title}>
            <h4>{words.title} · {group.questions.length}</h4>
            <ul>
              {#each first(group.id, group.questions) as item (item.id)}
                <QuestionRow
                  question={item}
                  onanswer={(choice) => answer([item], choice)}
                  onreview={() => (reviewing = item)}
                />
              {/each}
            </ul>
            {@render more(group.id, group.questions.length)}
            {#if open(group.questions).length > 1}
              <div class="actions">
                <Button kind="link" onclick={() => answer(open(group.questions), 'reject')}>
                  {words.rejectAll}
                </Button>
                {#if 'acceptAll' in words}
                  <Button icon="check" onclick={() => answer(open(group.questions), 'accept')}>
                    {words.acceptAll(open(group.questions).length)}
                  </Button>
                {/if}
              </div>
            {/if}
          </section>
        {:else}
          <p>{t.noQuestions}</p>
        {/each}
      </section>
    {/if}
  {/if}
</div>

{#if comparing}
  <CompareFile
    problem={comparing}
    onaccept={() => problem(comparing!.id, 'accept')}
    onlocate={() => {
      locating = comparing!.locate
      comparing = null
    }}
    onclose={() => (comparing = null)}
  />
{/if}
{#if reviewing}
  <CompareQuestion
    question={reviewing}
    onanswer={(choice, gameId) => answer([reviewing!], choice, gameId)}
    onclose={() => (reviewing = null)}
  />
{/if}
{#if locating}
  <Locate target={locating} onclose={() => (locating = null)} />
{/if}

<style>
  h4 {
    margin: 14px 0 2px;
    font: inherit;
    font-weight: 620;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  ul > :global(li) {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
    min-height: 62px;
    padding: 13px 10px;
    border-bottom: 1px solid var(--line);
  }
  ul > :global(li > div) {
    flex: 1;
    min-width: 115px;
  }
  ul > :global(li b) {
    font-size: 13.5px;
    font-weight: 580;
  }
  ul > :global(li small) {
    display: block;
    margin-top: 4px;
  }
  .blank {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    min-height: 170px;
    color: var(--muted);
    text-align: center;
  }
  .blank > :global(svg) {
    color: var(--good);
  }
</style>
