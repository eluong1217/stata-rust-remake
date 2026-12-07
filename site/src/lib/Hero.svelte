<script lang="ts">
  import { keyboardScroll } from './scroll';
  import Icon from './Icon.svelte';
  import { github } from './links';

  const output = `. set obs 5
. generate x = _n
. summarize x

    Variable |       Obs        Mean    Std. dev.       Min        Max
-------------+--------------------------------------------------------
           x |         5           3    1.581139          1          5`;
</script>

<section class="hero shell" aria-labelledby="hero-title">
  <div class="hero-copy">
    <h1 id="hero-title">Run do-files without a license. <span class="gradient-text">Built for agents.</span></h1>
    <p>Use opendo from the command line, the desktop app, or an MCP client.</p>
    <div class="hero-actions">
      <a class="button primary" href="#download"><Icon name="download" size={19} /> Download</a>
      <a class="button secondary" href={github}>View on GitHub</a>
    </div>
  </div>

  <figure class="terminal">
    <figcaption class="window-bar">
      <span class="window-dots" aria-hidden="true"><i></i><i></i><i></i></span>
      Example terminal session
    </figcaption>
    <div class="code-scroll" role="region" use:keyboardScroll aria-label="Example do-file output"><pre><code><span class="prompt">$</span> opendo run analysis.do

{output}</code></pre></div>
  </figure>
</section>
