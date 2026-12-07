<script lang="ts">
  import { tickets } from './links';
</script>

<section class="shell benchmarks" aria-label="Benchmarks and license">
  <dl class="stats card">
    <div><dt>Batch startup vs ~16 s</dt><dd>0.03 s</dd></div>
    <div><dt><code>collapse</code> at 1M rows</dt><dd>~15× faster</dd></div>
    <div><dt><code>sort</code> at 1M rows</dt><dd>~2× faster</dd></div>
    <div><dt>Open-source license</dt><dd><a href="#license">MIT <span>OR</span> Apache-2.0</a></dd></div>
  </dl>
  <p class="method-link">Compared with Stata 13.1. <a href="#methodology">How we measured</a></p>
  <div class="methodology" id="methodology" tabindex="-1">
    <h2>Benchmark methodology</h2>
    <p>Measured on 2026-12-07 in one benchmark session with synthetic datasets of 1M and 10M rows, each with four numeric variables. Stata 13.1 ran commands quietly using its timer and took the best of three. opendo was timed as whole runs minus a setup-only run. Both ran on the same Apple Silicon Mac under load. These measurements are informal.</p>
    <p><code>tabulate</code> with 100 groups (0.85 s vs 0.33 s) and <code>save</code> + <code>use</code> (0.44 s vs 0.07 s) were slower in opendo at 1M rows. At 10M rows, <code>save</code> + <code>use</code> peaked at 3.2 GB vs ~0.3 GB. Large-file memory use remains open in <a href={tickets}>T162</a>.</p>
  </div>
</section>
