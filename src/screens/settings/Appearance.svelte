<script lang="ts">
  import { app, type Theme } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import Icon from '../../parts/Icon.svelte'

  /** Settings › Appearance. The button in the top bar changes the same setting. */
  const words = text.settings
  const themes: Theme[] = ['system', 'light', 'dark']
</script>

<div class="heading"><h3 tabindex="-1">{words.appearance}</h3></div>
<section>
  <h4 id="theme">{words.theme}</h4>
  <div class="choices" role="group" aria-labelledby="theme">
    {#each themes as theme (theme)}
      {const chosen = $derived(app.theme === theme)}
      <button type="button" aria-pressed={chosen} onclick={() => app.setTheme(theme)}>
        <span class={['mini', theme]}></span>
        <span class="name">
          {words.themes[theme]}
          {#if chosen}<Icon name="verified" />{/if}
        </span>
      </button>
    {/each}
  </div>
  <p class="hint" role="status">{words.themeText[app.theme]}</p>
</section>

<style>
  .choices {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 15px;
  }
  button {
    display: grid;
    gap: 12px;
    padding: 11px;
    border: 1px solid var(--line);
    border-radius: 9px;
    text-align: left;
    font-weight: 550;
  }
  button[aria-pressed='true'] {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
    background: var(--tint);
    color: var(--accent);
  }
  .name {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 9px;
    min-height: 18px;
  }
  /* A small window: the top bar, a side column, and lines of a list. */
  .mini {
    display: grid;
    grid-template-columns: 26% 1fr;
    height: 116px;
    overflow: hidden;
    background: #f8f9fc;
    border: 1px solid #75859950;
    border-top: 20px solid #142439;
    border-radius: 5px;
  }
  .mini::before {
    content: '';
    background: #e0e6ed;
    border-right: 1px solid #98acbe40;
  }
  .mini::after {
    content: '';
    margin: 13px 9px;
    background:
      linear-gradient(#49bcab, #49bcab) 0 0 / 55% 7px no-repeat,
      repeating-linear-gradient(transparent 0 10px, #9eafbf60 10px 14px) 0 9px / 100% 100% no-repeat;
  }
  .mini.dark {
    background: #1b212b;
  }
  .mini.dark::before {
    background: #101621;
  }
  .mini.system {
    background: linear-gradient(116deg, #f4f6fa 50%, #1b212b 50%);
  }
  @media (max-width: 640px) {
    .choices {
      gap: 8px;
    }
    button {
      padding: 7px;
      gap: 7px;
    }
    .mini {
      height: 70px;
      border-top-width: 12px;
    }
  }
  @media (max-width: 420px) {
    .name {
      font-size: 12px;
      gap: 2px;
    }
  }
</style>
