<script lang="ts">
  import { api } from '../../lib/api'
  import { text } from '../../lib/text'
  import type { Answer, MediaType, Question, QuestionSide } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import PickGame from './PickGame.svelte'

  interface Props {
    /** One question, or those about artwork that one game can take. */
    questions: Question[]
    /** What they are about. */
    name: string
    onanswer: (answer: Answer, gameId?: number) => void
    /** For artwork without a game. */
    ondelete: () => void
    onclose: () => void
  }
  let { questions, name, onanswer, ondelete, onclose }: Props = $props()
  const t = text.attention
  /** More pictures than this say nothing new, and each has to be read. */
  const MOST = 12
  const question = $derived(questions[0]!)
  const needsGame = $derived(question.kind === 'unmatched-media')
  let game = $state<number | null>(null)
  const group = $derived(t.groups[question.kind])
</script>

{#snippet side(title: string, value: QuestionSide, shows: MediaType | null)}
  <section aria-label={title}>
    <h3 class="kicker">{title}</h3>
    {#if value.fileId !== null && shows !== 'video' && shows !== 'manual'}
      <img src={api.pictureUrl(value.fileId, 'small')} alt={value.text} />
    {/if}
    <p class="value">{value.text}</p>
    {#if value.source}<small>{value.source}</small>{/if}
  </section>
{/snippet}

<Dialog title={name} width={640} {onclose}>
  <p>{question.evidence}</p>
  {#if needsGame}<PickGame bind:chosen={game} />{/if}
  <div class="sides">
    {#if question.current}{@render side(t.vaultNow, question.current, question.shows)}{/if}
    {#each questions.slice(0, MOST) as { id, incoming, shows } (id)}
      {@render side(needsGame && shows ? text.media[shows] : t.incoming, incoming, shows)}
    {/each}
  </div>
  {#if questions.length > MOST}<p>{t.moreFiles(questions.length - MOST)}</p>{/if}
  {#snippet actions()}
    <Button kind="plain" onclick={() => onanswer(question.ignored ? 'restore' : 'ignore')}>
      {question.ignored ? t.restore : t.ignore}
    </Button>
    {#if !needsGame || !question.ignored}
      <Button onclick={() => (needsGame ? ondelete() : onanswer('reject'))}>{group.reject}</Button>
    {/if}
    <Button
      kind="primary"
      icon="check"
      disabled={needsGame && game === null}
      onclick={() => onanswer('accept', game ?? undefined)}
    >
      {group.accept}
    </Button>
  {/snippet}
</Dialog>

<style>
  .sides {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 180px), 1fr));
    gap: 16px;
    margin-top: 14px;
  }
  section {
    border-top: 1px solid var(--line);
    padding-top: 12px;
  }
  h3 {
    margin-bottom: 8px;
  }
  .value {
    color: var(--text);
    white-space: pre-line;
  }
  img {
    display: block;
    max-width: 100%;
    max-height: 220px;
    margin-bottom: 8px;
    border-radius: var(--radius);
  }
</style>
