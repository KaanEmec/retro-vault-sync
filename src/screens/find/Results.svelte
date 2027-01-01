<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { date } from '../../lib/format'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import type {
    Answer,
    FoundChoice,
    FoundGame,
    FoundPicture,
    FoundValue,
    LookupStatus,
    Verdict,
  } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Select from '../../parts/Select.svelte'
  import { find } from './words'

  /** What the lookup found, game by game: theirs beside yours, and the person's choice. */
  interface Props {
    status: LookupStatus
    onprogress: () => void
    onagain: (games: number[]) => void
  }
  let { status, onprogress, onagain }: Props = $props()

  const THUMBNAILS = 'libretro thumbnails'
  const siteName = (id: string) => (id === 'databases' ? find.databasesName : THUMBNAILS)
  const ORDER: Verdict[] = ['same_file', 'known', 'same_name', 'title_only', 'nothing', 'queued']
  const TABS: (Verdict[] | null)[] = [
    null,
    ['same_file'],
    ['known'],
    ['same_name', 'title_only'],
    ['nothing'],
    ['queued'],
  ]

  let games = $state.raw<FoundGame[]>([])
  let tab = $state(0)
  let chosenId = $state<number | null>(null)
  let said = $state('')
  let busy = $state(false)

  const undone = $derived(status.state === 'undone')
  const going = $derived(!['finished', 'undone'].includes(status.state))
  const shown = $derived(
    games
      .filter((game) => !TABS[tab] || TABS[tab]!.includes(game.verdict))
      .sort((a, b) => ORDER.indexOf(a.verdict) - ORDER.indexOf(b.verdict)),
  )
  /** The list's groups: name matches by console, so that a whole console is answered at once. */
  const groups = $derived.by(() => {
    const out: { key: string; title: string; verdict: Verdict; games: FoundGame[] }[] = []
    for (const game of shown) {
      const byConsole = game.verdict === 'same_name'
      const key = byConsole ? `${game.verdict}:${game.system}` : game.verdict
      let group = out.find((one) => one.key === key)
      if (!group) {
        const title = byConsole
          ? `${find.verdicts.same_name} · ${app.systemName(game.system)}`
          : find.verdicts[game.verdict]
        group = { key, title, verdict: game.verdict, games: [] }
        out.push(group)
      }
      group.games.push(game)
    }
    return out
  })
  const flat = $derived(groups.flatMap((group) => group.games))
  const game = $derived(flat.find((one) => one.id === chosenId) ?? flat[0] ?? null)
  const at = $derived(game ? flat.indexOf(game) : -1)
  const asking = $derived(!!game?.questions.length && !undone)
  const open = $derived(games.filter((one) => one.questions.length && one.answer === null).length)

  async function load() {
    try {
      games = await api.lookupResults()
    } catch (error) {
      app.fail(error)
    }
  }
  // Again when the lookup goes on or a choice changed it.
  $effect(() => {
    void status
    void load()
  })

  async function run(work: () => Promise<unknown>, done: string) {
    busy = true
    try {
      await work()
      said = done
      await load()
    } catch (error) {
      app.fail(error)
    } finally {
      busy = false
    }
  }

  function answer(one: FoundGame, reply: Answer) {
    const words = reply === 'accept' ? find.sameGame : find.notSame
    void run(
      () => api.answerQuestions(one.questions, reply, one.id),
      find.answered(one.title, words),
    )
  }
  function acceptAll(group: FoundGame[]) {
    const waiting = group.filter((one) => one.answer === null)
    void run(
      () =>
        api.answerQuestions(
          waiting.flatMap((one) => one.questions),
          'accept',
        ),
      find.acceptAll(waiting.length, app.systemName(group[0]!.system)),
    )
  }
  function choose(one: FoundGame, choice: FoundChoice, words: string) {
    void run(() => api.chooseFound(one.id, choice), `${one.title}: ${words}`)
  }
  function undo() {
    void run(() => api.undoLookup(), find.undoneTitle)
  }

  let list = $state<HTMLDivElement>()
  const selectedId = $derived(game?.id)
  async function move(step: number) {
    const next = flat[Math.max(0, Math.min(flat.length - 1, at + step))]
    if (!next) return
    chosenId = next.id
    said = `${next.title}: ${summary(next)}`
    await tick()
    const row = list?.querySelector<HTMLElement>('[aria-current="true"]')
    if (document.activeElement?.classList.contains('game')) row?.focus({ preventScroll: true })
    row?.scrollIntoView?.({ block: 'nearest' })
  }

  function onkeydown(event: KeyboardEvent) {
    if (!isFree(event) || !game) return
    const target = event.target as Element
    if (target.closest?.('[role=tablist], select')) return
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      move(event.key === 'ArrowDown' ? 1 : -1)
    } else if ((event.key === '1' || event.key === '2') && asking && !busy) {
      event.preventDefault()
      answer(game, event.key === '1' ? 'accept' : 'reject')
    }
  }

  function why(one: FoundGame): string {
    const site = siteName(one.pictures[0]?.site ?? 'databases')
    return {
      same_file: find.sameFileWhy,
      known: find.knownWhy,
      same_name: find.sameNameWhy(site),
      title_only: find.titleOnlyWhy(site),
      nothing: find.nothingWhy,
      queued: find.queuedWhy,
    }[one.verdict]
  }
  const summary = (one: FoundGame) =>
    find.summary({
      verdict: one.verdict,
      answer: one.answer,
      filled:
        one.fields.filter((field) => field.taken && isGap(field)).length +
        one.pictures.filter((picture) => ['beside', 'main'].includes(picture.placed)).length,
      compare: one.fields.filter((field) => !isGap(field)).length,
    })
  /** Not one that an import brought a value for after the lookup, which is compared. */
  const isGap = (field: FoundValue) => field.gap && field.mine === null
  const fieldName = (field: FoundValue) => text.fields[field.field]

  function pictureState(picture: FoundPicture): string {
    if (picture.placed === 'waiting') return find.waits
    if (picture.placed === 'refused') return find.noTitle
    if (picture.placed === 'out') return find.leftOut
    return picture.placed === 'main' || !picture.beside ? find.addedAsMain : find.addedBeside
  }
  const src = (picture: FoundPicture) =>
    picture.placed === 'waiting' && picture.question !== null
      ? api.foundPictureUrl(picture.question)
      : picture.fileId !== null && ['beside', 'main'].includes(picture.placed)
        ? api.pictureUrl(picture.fileId, 'small')
        : null
</script>

<svelte:window {onkeydown} />

<div class="stage results">
  <div class="heading">
    <div>
      <h2 {@attach arrive}>{find.lookedUp(status.games)}</h2>
      <p>{find.resultsText}</p>
    </div>
    {#if !undone}
      <Button icon="undo" disabled={busy} onclick={undo}>{find.undo}</Button>
    {/if}
  </div>

  {#if undone}
    <Notice icon="undo" title={find.undoneTitle} text={find.undoneText}>
      {#snippet action()}
        <Button onclick={() => onagain(games.map((one) => one.id))}>{find.again}</Button>
      {/snippet}
    </Notice>
  {:else if going}
    <Notice
      icon="clock"
      tone={status.state === 'running' ? 'plain' : 'warn'}
      title={find.stillTitle(status)}
      text={find.stillText(games.filter((one) => one.verdict === 'queued').length)}
    >
      {#snippet action()}
        <Button onclick={onprogress}>{find.showProgress}</Button>
      {/snippet}
    </Notice>
  {/if}

  <div class="tabs" role="group" aria-label={find.show}>
    {#each find.tabs as name, i (name)}
      {const count = $derived(
        games.filter((one) => !TABS[i] || TABS[i]!.includes(one.verdict)).length,
      )}
      <!-- Rare, so it shows only with games in it. -->
      {#if count || !TABS[i]?.includes('known')}
        <Button
          kind="plain"
          aria-pressed={tab === i}
          onclick={() => {
            tab = i
            chosenId = null
          }}
        >
          {name} <small>{count}</small>
        </Button>
      {/if}
    {/each}
  </div>

  {#if !flat.length}
    <p class="muted">{find.noGames}</p>
  {:else}
    <div class="split">
      <nav aria-label={find.game}>
        <div class="menu">
          <Button
            kind="icon"
            icon="prev"
            label={find.previous}
            disabled={at <= 0}
            onclick={() => move(-1)}
          />
          <Select
            label={find.game}
            value={game?.id ?? null}
            options={flat.map((one) => ({ value: one.id, label: one.title }))}
            onchoose={(id) => (chosenId = id)}
          />
          <Button
            kind="icon"
            icon="next"
            label={find.next}
            disabled={at >= flat.length - 1}
            onclick={() => move(1)}
          />
          <small>{find.position(at + 1, flat.length)}</small>
        </div>
        <div class="list" bind:this={list}>
          {#each groups as group (group.key)}
            <section>
              <div class="between">
                <h3 class="kicker">{group.title} · {group.games.length}</h3>
                {#if group.verdict === 'same_name' && !undone && group.games.some((one) => one.answer === null)}
                  <Button kind="link" disabled={busy} onclick={() => acceptAll(group.games)}>
                    {find.acceptAll(
                      group.games.filter((one) => one.answer === null).length,
                      app.systemName(group.games[0]!.system),
                    )}
                  </Button>
                {/if}
              </div>
              <ul>
                {#each group.games as one (one.id)}
                  <li>
                    <button
                      type="button"
                      class="game"
                      aria-current={one === game}
                      onclick={() => (chosenId = one.id)}
                    >
                      <b>{one.title}</b>
                      <small>{app.systemName(one.system)} · {summary(one)}</small>
                    </button>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        </div>
      </nav>

      {#if game}
        <section
          class="well"
          aria-labelledby="found-game"
          {@attach (node) => {
            void selectedId
            node.scrollTop = 0
          }}
        >
          <h3 id="found-game">{game.title}</h3>
          <p>{app.systemName(game.system)}{game.region ? ` · ${game.region}` : ''}</p>
          {#if game.answer === 'yes'}
            <Notice icon="check" tone="good" title={find.yesTitle} text={find.yesText} />
          {:else if game.answer === 'no'}
            <Notice icon="dash" title={find.noTitle} text={find.noText} />
          {:else}
            <Notice
              icon={game.verdict === 'same_file'
                ? 'verified'
                : game.verdict === 'nothing'
                  ? 'dash'
                  : 'unknown'}
              tone={game.verdict === 'same_file'
                ? 'good'
                : game.questions.length
                  ? 'warn'
                  : 'plain'}
              title={find.verdicts[game.verdict]}
              text={why(game)}
            />
          {/if}

          {#if game.file}
            <dl class="facts">
              <dt>{find.file}</dt>
              <dd class="mono">{game.file}</dd>
              <dt>{find.console}</dt>
              <dd>{app.systemName(game.system)}</dd>
            </dl>
          {/if}

          {#if asking}
            <div class="line answer">
              <Button
                aria-pressed={game.answer === 'no'}
                disabled={busy}
                onclick={() => answer(game, 'reject')}
              >
                {find.notSame}
              </Button>
              <Button
                kind="primary"
                icon="check"
                aria-pressed={game.answer === 'yes'}
                disabled={busy}
                onclick={() => answer(game, 'accept')}
              >
                {find.sameGame}
              </Button>
            </div>
            <small class="muted">{find.keys}</small>
          {/if}

          {#if game.fields.length}
            <div class="part">
              <h4 class="kicker">{find.details}</h4>
              <table>
                <thead>
                  <tr>
                    <th scope="col"><span class="sr-only">{find.details}</span></th>
                    <th scope="col">{find.yours}</th>
                    <th scope="col">{find.found}</th>
                    <th scope="col"><span class="sr-only">{find.details}</span></th>
                  </tr>
                </thead>
                <tbody>
                  {#each game.fields as field (field.field)}
                    {const name = $derived(fieldName(field))}
                    <tr>
                      <th scope="row">{name}</th>
                      <td>
                        {field.mine ?? find.empty}
                        {#if field.edited}<small>{find.editedByYou}</small>{/if}
                      </td>
                      <td>
                        <b>{field.found}</b>
                        <small>{isGap(field) ? find.wasMissing(field.by) : field.by}</small>
                      </td>
                      <td class="choice">
                        {#if isGap(field)}
                          <span>{field.taken ? find.filledIn : find.leftEmpty}</span>
                          {#if !undone}
                            <Button
                              kind="link"
                              aria-label={`${field.taken ? text.common.undo : find.fillIn}: ${name}`}
                              disabled={busy}
                              onclick={() =>
                                choose(
                                  game,
                                  { about: 'field', field: field.field, take: !field.taken },
                                  field.taken ? find.leftEmpty : find.filledIn,
                                )}
                            >
                              {field.taken ? text.common.undo : find.fillIn}
                            </Button>
                          {/if}
                        {:else}
                          <div class="line" role="group" aria-label={name}>
                            <Button
                              kind="plain"
                              aria-pressed={!field.taken}
                              disabled={busy || undone}
                              onclick={() =>
                                choose(
                                  game,
                                  { about: 'field', field: field.field, take: false },
                                  field.edited ? find.keepEdit : find.keepMine,
                                )}
                            >
                              {field.edited ? find.keepEdit : find.keepMine}
                            </Button>
                            <Button
                              kind="plain"
                              aria-pressed={field.taken}
                              disabled={busy || undone}
                              onclick={() =>
                                choose(
                                  game,
                                  { about: 'field', field: field.field, take: true },
                                  find.takeNew,
                                )}
                            >
                              {find.takeNew}
                            </Button>
                          </div>
                          {#if field.edited && !field.taken}<small>{find.ownEdit}</small>{/if}
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}

          {#if game.pictures.length}
            <div class="part">
              <h4 class="kicker">{find.pictures}</h4>
              <ul class="pictures">
                {#each game.pictures as picture (picture.id)}
                  {const kind = $derived(text.media[picture.kind])}
                  {const url = $derived(src(picture))}
                  <li>
                    <div class="pair">
                      {#if picture.yours !== null}
                        <figure>
                          <img src={api.pictureUrl(picture.yours, 'small')} alt={find.yourMain} />
                          <figcaption>{find.yours}</figcaption>
                        </figure>
                      {/if}
                      {#if url}
                        <figure>
                          <img src={url} alt={find.foundAt(siteName(picture.site))} />
                          <figcaption>{find.found}</figcaption>
                        </figure>
                      {/if}
                    </div>
                    <div>
                      <b>{picture.beside ? find.another(kind) : kind}</b>
                      <small>{siteName(picture.site)} · {pictureState(picture)}</small>
                      {#if picture.beside && !['waiting', 'refused'].includes(picture.placed)}
                        <small>{find.besideText(picture.chosen)}</small>
                        <div class="line" role="group" aria-label={find.another(kind)}>
                          {#each [['leave', find.leave], ['beside', find.beside], ['main', find.main]] as const as [take, words] (take)}
                            <Button
                              kind="plain"
                              aria-pressed={(take === 'leave' ? 'out' : take) === picture.placed}
                              disabled={busy || undone}
                              onclick={() =>
                                choose(game, { about: 'picture', id: picture.id, take }, words)}
                            >
                              {words}
                            </Button>
                          {/each}
                        </div>
                      {:else if ['main', 'out'].includes(picture.placed) && !undone}
                        {const taking = $derived(picture.placed === 'out')}
                        <Button
                          kind="link"
                          aria-label={`${taking ? find.add : text.common.undo}: ${kind}`}
                          disabled={busy}
                          onclick={() =>
                            choose(
                              game,
                              { about: 'picture', id: picture.id, take: taking ? 'main' : 'leave' },
                              taking ? find.addedAsMain : find.leftOut,
                            )}
                        >
                          {taking ? find.add : text.common.undo}
                        </Button>
                      {/if}
                    </div>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}

          {#if game.credits.length}
            <div class="part">
              <h4 class="kicker">{find.credits}</h4>
              {#each game.credits as credit (credit.site)}
                <p>
                  <b>{siteName(credit.site)}</b>
                  <small>
                    {[...credit.by, credit.what.join(', '), credit.id, date(credit.at)]
                      .filter(Boolean)
                      .join(' · ')}
                  </small>
                  {#if credit.licence}<small>{find.licenceOf(credit.licence)}</small>{/if}
                </p>
              {/each}
            </div>
          {/if}
        </section>
      {/if}
    </div>
  {/if}
</div>
<div class="task-dock bar">
  <div>
    <b>{find.open(open)}</b>
    <small>{find.openText(open)}</small>
  </div>
  <Button kind="primary" onclick={() => app.backToVault()}>{find.done}</Button>
</div>
<p class="sr-only" role="status">{said}</p>

<style>
  .results {
    display: flex;
    flex-direction: column;
  }
  .results > :global(*) {
    flex: none;
  }
  .results > .split {
    grid-template-columns: minmax(220px, 1fr) minmax(0, 2fr);
    flex: 1;
    min-height: 200px;
    grid-template-rows: minmax(0, 1fr);
    align-items: stretch;
  }
  nav,
  .well {
    overflow: auto;
  }
  nav {
    padding: 3px;
  }
  ul,
  figure,
  .facts dd {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .heading > div {
    flex: 1 1 380px;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-bottom: 16px;
  }
  .tabs :global([aria-pressed='true']) {
    background: var(--tint);
    color: var(--accent);
  }
  nav section {
    margin-bottom: 16px;
  }
  .menu {
    display: none;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
  }
  .menu > :global(div) {
    flex: 1;
  }
  .game {
    display: grid;
    gap: 2px;
    width: 100%;
    padding: 9px 10px;
    text-align: left;
    border-radius: var(--radius);
    border-bottom: 1px solid var(--line);
  }
  .game[aria-current='true'] {
    background: var(--tint);
    box-shadow: inset 3px 0 var(--accent);
  }
  .facts {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);
    gap: 4px 14px;
    margin: 10px 0;
  }
  .facts dd {
    overflow-wrap: anywhere;
  }
  .answer {
    margin: 10px 0 4px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 6px 8px 6px 0;
    text-align: left;
    vertical-align: top;
  }
  tbody tr {
    border-top: 1px solid var(--line);
  }
  td small,
  .pictures small,
  .part p small {
    display: block;
    color: var(--muted);
  }
  .choice :global([aria-pressed='true']) {
    color: var(--accent);
    background: var(--tint);
    font-weight: 650;
  }
  .pictures li {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    padding: 8px 0;
    border-top: 1px solid var(--line);
  }
  .pictures :global([aria-pressed='true']) {
    color: var(--accent);
    font-weight: 650;
  }
  .pictures {
    margin-block: 8px;
  }
  .part h4 {
    margin-top: 0;
  }
  .pair {
    display: flex;
    gap: 6px;
  }
  figure img {
    width: 64px;
    height: 64px;
    object-fit: contain;
    border-radius: 6px;
    background: var(--bar);
  }
  figcaption {
    font-size: 11px;
    color: var(--muted);
  }
  .bar > div {
    flex: 1;
  }
  .bar small {
    display: block;
    color: var(--muted);
  }
  @media (max-height: 480px) {
    .results > .split {
      flex: none;
      height: max(260px, 70vh);
    }
  }
  /* Narrow windows: one game at a time, chosen from a menu. */
  @media (max-width: 909px) {
    .menu {
      display: flex;
    }
    /* Keep the current system's group action with the selector. */
    .list ul,
    .list h3,
    .list section:not(:has([aria-current='true'])) {
      display: none;
    }
    nav section,
    .menu {
      margin-bottom: 0;
    }
    .results > .split {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
      min-height: 260px;
      gap: 8px;
    }
  }
</style>
