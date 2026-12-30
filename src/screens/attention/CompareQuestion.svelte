<script lang="ts">
  import { api } from '../../lib/api'
  import { text } from '../../lib/text'
  import type { Answer, Question, QuestionSide } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import PickGame from './PickGame.svelte'
  import { questionTitle } from './words'

  interface Props {
    question: Question
    onanswer: (answer: Answer, gameId?: number) => void
    onclose: () => void
  }
  let { question, onanswer, onclose }: Props = $props()
  const t = text.attention
  const needsGame = $derived(question.kind === 'unmatched-media')
  let game = $state<number | null>(null)
  const group = $derived(t.groups[question.kind])
</script>

{#snippet side(title: string, value: QuestionSide)}
  <section aria-label={title}>
    <h3 class="kicker">{title}</h3>
    {#if value.fileId !== null}
      <img src={api.pictureUrl(value.fileId, 'small')} alt={value.text} />
    {/if}
    <p class="value">{value.text}</p>
    {#if value.source}<small>{value.source}</small>{/if}
  </section>
{/snippet}

<Dialog title={questionTitle(question)} {onclose}>
  <p>{question.evidence}</p>
  <div class="sides">
    {#if question.current}{@render side(t.vaultNow, question.current)}{/if}
    {@render side(t.incoming, question.incoming)}
  </div>
  {#if needsGame}<PickGame bind:chosen={game} />{/if}
  {#snippet actions()}
    <Button kind="plain" onclick={() => onanswer(question.ignored ? 'restore' : 'ignore')}>
      {question.ignored ? t.restore : t.ignore}
    </Button>
    <Button onclick={() => onanswer('reject')}>{group.reject}</Button>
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
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 16px;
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
