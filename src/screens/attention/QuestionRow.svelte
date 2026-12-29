<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Answer, Question } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import { difference, questionTitle } from './words'

  interface Props {
    question: Question
    onanswer: (answer: Answer) => void
    onreview: () => void
  }
  let { question, onanswer, onreview }: Props = $props()
</script>

<li aria-label={questionTitle(question)}>
  {#if question.game}
    <SystemMark system={question.game.system} name={app.systemName(question.game.system)} />
  {:else}
    <Icon name="unknown" />
  {/if}
  <div>
    <b>{questionTitle(question)}</b>
    <small>{difference(question)}</small>
    <small>{question.evidence}</small>
  </div>
  <Button kind="link" onclick={() => onanswer(question.ignored ? 'restore' : 'ignore')}>
    {question.ignored ? text.attention.restore : text.attention.ignore}
  </Button>
  <Button kind="link" onclick={() => onanswer('reject')}>
    {text.attention.groups[question.kind].reject}
  </Button>
  <Button onclick={onreview}>{text.attention.review}</Button>
</li>
