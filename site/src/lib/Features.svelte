<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte';

  const features: { icon: IconName; title: string; description: string; commands: string }[] = [
    { icon: 'network', title: 'MCP server', description: 'Run do-files and inspect or export datasets while keeping a session open between calls.', commands: 'opendo mcp' },
    { icon: 'table', title: '.dta datasets', description: 'Read releases 113, 114, 115, and 117–119. The Rust library writes 117–119, and the do-file save command writes 117.', commands: 'use · save' },
    { icon: 'file', title: 'Excel and CSV', description: 'Import Excel or fixed-width text, read and write delimited files, and export .dta datasets to CSV or Parquet from the CLI.', commands: 'import excel · export delimited' },
    { icon: 'chart', title: 'Regression and margins', description: 'Fit linear, binary outcome, and panel models. Compute marginal effects after regress, store estimates, and format tables with esttab.', commands: 'regress · logit · probit · xtreg' },
    { icon: 'screen', title: 'Desktop app', description: 'Run commands interactively, edit and run do-files in tabs, and browse, filter, or edit datasets in a grid.', commands: 'opendo-gui' },
    { icon: 'shield', title: 'Clean-room tested', description: 'CI replays corpus cases against recorded Stata 13.1 output and checks the corpus manifest.', commands: 'cargo xtask corpus verify' }
  ];
</script>

<section class="shell section" id="features" tabindex="-1" aria-labelledby="features-title">
  <h2 id="features-title">Features</h2>
  <p class="section-intro">Generate and recode values, sort and reshape data, merge or append datasets, and compute grouped and descriptive statistics.</p>
  <div class="feature-grid">
    {#each features as feature}
      <article class="feature card">
        <span class="feature-icon"><Icon name={feature.icon} size={29} /></span>
        <div>
          <h3>{feature.title}</h3>
          <p>{feature.description}</p>
          <code>{feature.commands}</code>
        </div>
      </article>
    {/each}
  </div>
</section>
