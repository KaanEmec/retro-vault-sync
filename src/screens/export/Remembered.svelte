<script lang="ts">
  import { text } from '../../lib/text'
  import Icon from '../../parts/Icon.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'
  import { appsOf, iconOf, placeOf, statusOf } from './remembered'
  import { task } from './task.svelte'
</script>

<!-- Before the locations, because one of these is chosen most often. -->
<section class="remembered">
  <div class="kicker">{text.remembered.kicker}</div>
  <!-- There before its text, so that screen readers say the text when it comes. -->
  <div aria-live="polite">
    {#if task.said}<Notice icon="verified" tone="good" title={task.said} />{/if}
  </div>
  {#each task.remembered ?? [] as one (one.id)}
    {const status = $derived(statusOf(one))}
    <Row
      icon={iconOf(one)}
      title={one.name}
      text="{placeOf(one)} · {appsOf(one)}"
      chosen={task.chosenRemembered?.id === one.id}
      onclick={() => task.chooseRemembered(one.id)}
    >
      {#snippet end()}
        <span class="status {status.tone}"><Icon name={status.icon} />{status.words}</span>
        <Icon name="next" />
      {/snippet}
    </Row>
  {:else}
    {#if task.remembered}<p>{text.remembered.none}</p>{/if}
  {/each}
</section>

<style>
  .remembered {
    margin-bottom: 22px;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .good {
    color: var(--good);
  }
  .warn {
    color: var(--warn);
  }
</style>
