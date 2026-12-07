<script lang="ts">
  const layers = [
    { name: 'dta', description: '.dta reader and writer' },
    { name: 'data', description: 'Arrow-backed datasets' },
    { name: 'lang', description: 'Parser and do-file runtime' },
    { name: 'eval', description: 'Expression evaluator' },
    { name: 'commands', description: 'Registry and built-in commands' },
    { name: 'estimate', description: 'Models and result stores' },
    { name: 'output', description: 'Logs and result tables' }
  ];
</script>

<section class="shell section" id="under-the-hood" tabindex="-1" aria-labelledby="architecture-title">
  <div class="section-center">
    <h2 id="architecture-title">Under the hood</h2>
    <p>The Rust engine shares a command registry across the command line and desktop app.</p>
  </div>
  <div class="architecture card">
    <ol class="layer-stack" aria-label="Supported dependency order, from base crates to applications">
      {#each layers as layer}
        <li class="layer">
          <code>{layer.name}</code>
          <span>{layer.description}</span>
        </li>
      {/each}
      <li class="application-layer">
        <div class="layer"><code>cli</code><span>CLI and MCP server</span></div>
        <div class="layer"><code>gui</code><span>egui desktop app</span></div>
      </li>
    </ol>
  </div>
</section>
