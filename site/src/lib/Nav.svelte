<script lang="ts">
  import Icon from './Icon.svelte';
  import { github } from './links';

  const sections = [
    ['features', 'Features'],
    ['agents', 'Agents'],
    ['formats', 'Formats'],
    ['under-the-hood', 'Under the hood'],
    ['faq', 'FAQ']
  ];

  let menu: HTMLDetailsElement;
  let trigger: HTMLElement;

  function closeOnEscape(event: KeyboardEvent) {
    if (event.key === 'Escape' && menu.open && menu.contains(document.activeElement)) {
      menu.open = false;
      trigger.focus();
    }
  }
</script>

<svelte:window onkeydown={closeOnEscape} />

<a class="skip-link" href="#main">Skip to content</a>

{#snippet sectionLinks()}
  {#each sections as [id, label]}
    <a href={'#' + id} onclick={() => { if (menu.open) menu.open = false; }}>{label}</a>
  {/each}
{/snippet}

<header class="shell nav-frame">
  <nav class="nav card" aria-label="Primary">
    <a class="wordmark" href="#top">opendo</a>
    <div class="desktop-links">{@render sectionLinks()}</div>
    <div class="desktop-actions">
      <a class="button primary" href="#download">Download</a>
      <a href={github}>GitHub</a>
    </div>
    <details bind:this={menu} class="mobile-menu">
      <summary bind:this={trigger} aria-label="Navigation menu"><Icon name="menu" /></summary>
      <div class="mobile-links">
        {@render sectionLinks()}
        <a href="#download" onclick={() => { menu.open = false; }}>Download</a>
        <a href={github}>GitHub</a>
      </div>
    </details>
  </nav>
</header>
