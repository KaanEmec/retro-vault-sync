<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { app, type Place } from '../../lib/app.svelte'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type {
    Answer,
    Attention,
    Field,
    LocateTarget,
    MediaType,
    QuestionKind,
  } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import CheckFiles from '../../parts/CheckFiles.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Locate from '../../parts/Locate.svelte'
  import Notice from '../../parts/Notice.svelte'
  import SearchField from '../../parts/SearchField.svelte'
  import Select from '../../parts/Select.svelte'
  import Tick from '../../parts/Tick.svelte'
  import CompareFile from './CompareFile.svelte'
  import CompareQuestion from './CompareQuestion.svelte'
  import DeleteArtwork from './DeleteArtwork.svelte'
  import {
    itemsOf,
    narrowed,
    rowsOf,
    sortValue,
    systemOf,
    typeName,
    type Row,
    type RowType,
    type SortKey,
  } from './rows'
  import Table from './Table.svelte'

  let { place }: { place: Extract<Place, { name: 'attention' }> } = $props()
  const t = text.attention

  let data = $state.raw<Attention | null>(null)
  let showIgnored = $state(false)
  let search = $state('')
  let type = $state<RowType | null>(untrack(() => place.type ?? null))
  let system = $state<string | null>(null)
  let shows = $state<MediaType | null>(null)
  let detail = $state<Field | null>(null)
  let sort = $state<SortKey>('type')
  let descending = $state(false)
  let picked = $state.raw(new Set<string>())
  let locating = $state.raw<LocateTarget | null>(null)
  let comparing = $state.raw<Row | null>(null)
  let reviewing = $state.raw<Row[] | null>(null)
  let deleting = $state.raw<Row[] | null>(null)
  /** The place whose one item has been on screen, to go back once it is answered. */
  let seen: Place | null = null
  let asked = 0

  /** The one item a game sent the person here for. Ids of questions are numbers. */
  const isItem = (row: Row) =>
    place.item !== undefined &&
    (row.problem?.id === place.item || row.questions.some(({ id }) => String(id) === place.item))

  const all = $derived(data ? rowsOf(data) : [])
  const one = $derived(all.some(isItem))
  const visible = $derived(all.filter((row) => (one ? isItem(row) : showIgnored || !row.ignored)))

  /** What a filter offers: each value of the visible lines, and the chosen one. */
  function offered<V extends string>(values: (V | null)[], chosen: V | null): V[] {
    return [...new Set([...values, chosen])].filter((value) => value !== null)
  }
  const types = $derived(
    offered(
      visible.map((row) => row.type),
      type,
    ),
  )
  const systems = $derived(offered(visible.map(systemOf), system).sort())
  const kinds = $derived(
    offered(
      visible.flatMap((row) => row.shows),
      shows,
    ),
  )
  const details = $derived(
    offered(
      visible.map((row) => row.field),
      detail,
    ),
  )
  const ofDetail = (wanted: Field) => visible.filter((row) => row.field === wanted).length
  const ofType = (wanted: RowType) => itemsOf(visible.filter((row) => row.type === wanted))

  const order = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
  const rows = $derived.by(() => {
    const typed = search.trim().toLowerCase()
    const value = sortValue[sort]
    const names = (row: Row) => [row.name, ...row.questions.map(({ incoming }) => incoming.text)]
    return visible
      .filter(
        (row) =>
          (type === null || row.type === type) &&
          (system === null || systemOf(row) === system) &&
          (shows === null || row.shows.includes(shows)) &&
          (detail === null || row.field === detail) &&
          (!typed ||
            [...names(row), row.detail].some((part) => part.toLowerCase().includes(typed))),
      )
      .map((row) => narrowed(row, shows))
      .sort((a, b) => {
        const by = order.compare(value(a), value(b)) * (descending ? -1 : 1)
        return by || order.compare(a.name, b.name)
      })
  })

  /** Only what is on the list counts, so that a filter never hides what an answer touches. */
  const chosen = $derived(rows.filter((row) => picked.has(row.key)))
  const open = $derived(chosen.filter((row) => !row.ignored))
  const ignored = $derived(chosen.filter((row) => row.ignored))
  const unmatched = $derived(open.filter((row) => row.type === 'unmatched-media'))
  const changed = $derived(open.filter((row) => row.type === 'changed'))
  const answerable = $derived(
    open.filter((row) => row.questions.length && row.type !== 'unmatched-media'),
  )

  /** The words of the one kind of question, or those that fit every kind. */
  function label(which: 'accept' | 'reject', rows: Row[]) {
    const [first, ...others] = new Set(rows.map((row) => row.type as QuestionKind))
    const some = which === 'accept' ? t.acceptSome : t.rejectSome
    return first && !others.length
      ? `${t.groups[first][which]} · ${itemsOf(rows)}`
      : some(itemsOf(rows))
  }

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
      // Solving or ignoring the one item ends the visit from a game.
      if (all.some((row) => isItem(row) && !row.ignored)) seen = here
      else if (seen === here) app.back()
    } catch (error) {
      app.fail(error, () => load(here, include))
    }
  }

  async function run(command: () => Promise<unknown>) {
    comparing = reviewing = deleting = null
    try {
      await command()
    } catch (error) {
      app.fail(error)
    }
  }

  const answer = (rows: Row[], answer: Answer, gameId?: number) =>
    run(async () => {
      const problems = rows.flatMap((row) => row.problem?.id ?? [])
      const questions = rows.flatMap((row) => row.questions.map(({ id }) => id))
      if (problems.length) await api.answerProblems(problems, answer)
      if (questions.length) await api.answerQuestions(questions, answer, gameId)
      untick(rows)
    })
  function untick(rows: Row[]) {
    const done = new Set(rows.map((row) => row.key))
    picked = new Set([...picked].filter((key) => !done.has(key)))
  }
  const remove = (rows: Row[]) =>
    run(async () => {
      await api.deleteArtwork(rows.flatMap((row) => row.questions.map(({ id }) => id)))
      untick(rows)
    })
  const ignore = (row: Row) => answer([row], row.ignored ? 'restore' : 'ignore')

  function look(row: Row) {
    if (row.type === 'missing') locating = row.problem!.locate
    else if (row.type === 'changed') comparing = row
    else reviewing = [row]
  }

  function sortBy(key: SortKey) {
    descending = sort === key && !descending
    sort = key
  }
</script>

<div class={['page', { splitView: visible.length > 0 }]}>
  <div class="context">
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
        {#if data.certain && !one}
          <Notice icon="check" title={t.settleTitle(data.certain)} text={t.settleText}>
            {#snippet action()}
              <Button kind="primary" onclick={() => run(() => api.settleQuestions())}>
                {t.settle(data!.certain)}
              </Button>
            {/snippet}
          </Notice>
        {/if}
      {/if}
    {/if}
  </div>
  {#if visible.length}
    <div class="list">
      {#if !one}
        <div class="filters">
          <SearchField label={t.search} value={search} onsearch={(typed) => (search = typed)} />
          <Select
            label={t.type}
            value={type}
            options={[
              { value: null, label: t.everyType(itemsOf(visible)) },
              ...types.map((value) => ({
                value,
                label: `${typeName(value)} · ${ofType(value)}`,
              })),
            ]}
            onchoose={(value) => (type = value)}
          />
          <Select
            label={t.system}
            value={system}
            options={[
              { value: null, label: t.everySystem },
              ...systems.map((value) => ({ value, label: value || t.noSystem })),
            ]}
            onchoose={(value) => (system = value)}
          />
          {#if kinds.length}
            <Select
              label={t.shows}
              value={shows}
              options={[
                { value: null, label: t.showsAny },
                ...kinds.map((value) => ({ value, label: text.media[value] })),
              ]}
              onchoose={(value) => (shows = value)}
            />
          {/if}
          {#if details.length}
            <Select
              label={t.detail}
              value={detail}
              options={[
                { value: null, label: t.everyDetail },
                ...details.map((value) => ({
                  value,
                  label: `${text.fields[value]} · ${ofDetail(value)}`,
                })),
              ]}
              onchoose={(value) => (detail = value)}
            />
          {/if}
        </div>
        <div class="bulk" role="group" aria-label={t.bulk}>
          {#if chosen.length}
            <b role="status">{t.picked(itemsOf(chosen))}</b>
            {#if answerable.length}
              <Button icon="check" onclick={() => answer(answerable, 'accept')}>
                {label('accept', answerable)}
              </Button>
            {/if}
            {#if changed.length}
              <Button icon="check" onclick={() => answer(changed, 'accept')}>
                {t.useCurrentSome(changed.length)}
              </Button>
            {/if}
            {#if unmatched.length}
              <Button onclick={() => (reviewing = unmatched)}>{t.linkTo}</Button>
              <Button icon="remove" onclick={() => (deleting = unmatched)}>
                {t.deleteSome(itemsOf(unmatched))}
              </Button>
            {/if}
            {#if answerable.length}
              <Button onclick={() => answer(answerable, 'reject')}>
                {label('reject', answerable)}
              </Button>
            {/if}
            {#if open.length}
              <Button onclick={() => answer(open, 'ignore')}>
                {t.ignoreSome(itemsOf(open))}
              </Button>
            {/if}
            {#if ignored.length}
              <Button onclick={() => answer(ignored, 'restore')}>
                {t.restoreSome(itemsOf(ignored))}
              </Button>
            {/if}
            <Button kind="link" onclick={() => (picked = new Set())}>{t.clear}</Button>
          {:else}
            <small role="status">{t.rows(rows.length, itemsOf(rows))}</small>
          {/if}
        </div>
      {/if}
      {#if rows.length}
        <Table
          {rows}
          {picked}
          {sort}
          {descending}
          onpick={(keys) => (picked = keys)}
          onsort={sortBy}
          onopen={look}
          onignore={ignore}
        />
      {:else}
        <p>{t.nothingFits}</p>
      {/if}
    </div>
  {/if}
</div>

{#if comparing?.problem}
  <CompareFile
    problem={comparing.problem}
    onaccept={() => answer([comparing!], 'accept')}
    onlocate={() => {
      locating = comparing!.problem!.locate
      comparing = null
    }}
    onclose={() => (comparing = null)}
  />
{/if}
{#if reviewing}
  <CompareQuestion
    questions={reviewing.flatMap((row) => row.questions)}
    name={reviewing.length === 1 ? reviewing[0]!.name : t.linkTitle(itemsOf(reviewing))}
    onanswer={(choice, gameId) => answer(reviewing!, choice, gameId)}
    ondelete={() => {
      deleting = reviewing
      reviewing = null
    }}
    onclose={() => (reviewing = null)}
  />
{/if}
{#if deleting}
  <DeleteArtwork
    questions={deleting.flatMap((row) => row.questions)}
    ondelete={() => remove(deleting!)}
    onclose={() => (deleting = null)}
  />
{/if}
{#if locating}
  <Locate target={locating} onclose={() => (locating = null)} />
{/if}

<style>
  @media (min-width: 890px) and (min-height: 460px) {
    .splitView {
      display: grid;
      grid-template-columns: clamp(254px, 23cqw, 310px) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
      padding: 0;
    }
    .context,
    .list {
      overflow: auto;
      padding: var(--pad);
    }
    .splitView .context {
      background: var(--bar);
      border-right: 1px solid var(--line);
    }
    .context .heading {
      align-items: flex-start;
    }
    .list .filters {
      margin-top: 0;
    }
  }
  /* The list takes the height that is left, and scrolls by itself. */
  .list {
    display: flex;
    flex-direction: column;
  }
  .list > :global(*) {
    flex-shrink: 0;
  }
  .list > :global(.table) {
    flex-shrink: 1;
  }
  .heading > div {
    flex: 1 1 255px;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  .filters > :global(label) {
    flex: 2 1 180px;
  }
  .filters > :global(div) {
    flex: 1 1 142px;
    max-width: 260px;
  }
  @media (max-width: 560px) {
    .filters > :global(label) {
      flex-basis: 100%;
    }
    .filters > :global(div) {
      max-width: none;
    }
    .heading {
      margin-bottom: 8px;
    }
  }
  .bulk {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-height: var(--control);
    margin: 6px 0;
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
