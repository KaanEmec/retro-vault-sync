<script lang="ts">
  import type { Snippet } from 'svelte'
  import { text } from '../lib/text'
  import Icon from './Icon.svelte'

  /** The task owns the step list, its scrolling workspace and the actions under it. */
  interface Props {
    title: string
    icon: 'import' | 'export' | 'search'
    context?: string
    steps: string[]
    step: number
    onstep?: (step: number) => void
    children: Snippet
  }
  let { title, icon, context, steps, step, onstep, children }: Props = $props()
</script>

<div class="task">
  <div class="rail">
    <div class="identity">
      <span class="symbol"><Icon name={icon} size={21} /></span>
      <div>
        <h2 {title}>{title}</h2>
        {#if context}
          <small class="ellipsis" title={context}>{context}</small>
        {/if}
      </div>
    </div>
    <ol aria-label={text.common.steps}>
      {#each steps as name, i (name)}
        <li aria-current={i === step ? 'step' : undefined} class={{ done: i < step }}>
          {#snippet label()}
            <i>
              {#if i < step}<Icon name="check" size={14} />{:else}{i + 1}{/if}
            </i>
            {name}
          {/snippet}
          {#if onstep && i < step}
            <button type="button" onclick={() => onstep(i)}>{@render label()}</button>
          {:else}
            <span>{@render label()}</span>
          {/if}
        </li>
      {/each}
    </ol>
  </div>
  <div class="work">{@render children()}</div>
</div>

<style>
  .task,
  .work {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .work {
    flex-direction: column;
    overflow: auto;
  }
  .rail {
    flex: none;
    width: clamp(204px, 18vw, 248px);
    padding: var(--panel) 12px;
    overflow: auto;
    background: var(--bar);
    border-inline-end: 1px solid var(--line);
  }
  .identity,
  li > span,
  button {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .identity {
    padding: 0 6px 18px;
    margin-bottom: 16px;
    border-bottom: 1px solid var(--line);
  }
  .symbol {
    display: grid;
    place-items: center;
    flex: none;
    width: 38px;
    height: 38px;
    border-radius: 10px;
    background: var(--tint);
    color: var(--accent);
  }
  h2 {
    font-size: 17px;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  small {
    display: block;
    margin-top: 3px;
  }
  ol {
    display: grid;
    gap: 5px;
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--muted);
  }
  li {
    position: relative;
    border-radius: var(--radius);
  }
  li:not(:last-child)::after {
    content: '';
    position: absolute;
    top: calc(50% + 13px);
    height: calc(100% - 21px);
    left: 21px;
    border-left: 1px solid var(--line);
    pointer-events: none;
  }
  li > span,
  button {
    width: 100%;
    padding: 6px 10px;
    min-height: 42px;
    text-align: left;
    font-weight: 550;
  }
  i {
    display: grid;
    place-items: center;
    flex: none;
    width: 23px;
    height: 23px;
    border-radius: 50%;
    background: var(--raised);
    border: 1px solid var(--line);
    font-size: 12px;
    font-weight: 650;
    font-style: normal;
  }
  .done {
    color: var(--text);
  }
  .done i {
    background: var(--tint);
    color: var(--accent);
    border-color: transparent;
  }
  [aria-current] {
    background: var(--tint);
    color: var(--accent);
    box-shadow: inset 3px 0 var(--accent);
  }
  [aria-current] span {
    font-weight: 650;
  }
  [aria-current] i {
    background: var(--accent);
    color: var(--on-accent);
    border-color: transparent;
  }
  @media (max-width: 950px) {
    .task {
      flex-direction: column;
    }
    .rail,
    ol {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
    }
    .rail {
      justify-content: space-between;
      gap: 5px 12px;
      padding: 8px var(--panel);
      width: auto;
      border-inline-end: none;
      border-bottom: 1px solid var(--line);
    }
    .identity {
      gap: 7px;
      padding: 0;
      margin: 0;
      border: 0;
    }
    .identity > div {
      display: flex;
      align-items: baseline;
      gap: 8px;
    }
    h2 {
      font-size: 15px;
    }
    small {
      margin: 0;
      max-width: 30vw;
    }
    .symbol {
      width: 28px;
      height: 28px;
      border-radius: var(--radius);
    }
    ol {
      gap: 3px;
      font-size: 12px;
    }
    li:not(:last-child)::after {
      display: none;
    }
    li > span,
    button {
      gap: 5px;
      min-height: var(--compact);
      padding: 3px 6px;
    }
    [aria-current] {
      box-shadow: none;
    }
    i {
      width: 20px;
      height: 20px;
    }
  }
  @media (max-height: 480px) {
    .work :global(.stage) {
      flex: none;
      overflow: visible;
    }
  }
  @media (max-height: 480px) and (max-width: 950px) {
    .task {
      overflow: auto;
    }
    .work {
      flex: none;
      overflow: visible;
    }
  }
</style>
