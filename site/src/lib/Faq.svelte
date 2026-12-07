<script lang="ts">
  import { github } from './links';
</script>

<section class="shell section faq" id="faq" tabindex="-1" aria-labelledby="faq-title">
  <h2 id="faq-title">Common questions</h2>
  <details class="card" id="license">
    <summary>What license does opendo use? <span aria-hidden="true"></span></summary>
    <p>opendo is available under <a href={github + '/blob/main/LICENSE-MIT'}>MIT</a> OR <a href={github + '/blob/main/LICENSE-APACHE'}>Apache-2.0</a>.</p>
  </details>
  <details class="card">
    <summary>What does clean-room mean? <span aria-hidden="true"></span></summary>
    <p>opendo is implemented from public format specifications, public behavior documentation, and output observed by running real Stata.</p>
  </details>
  <details class="card">
    <summary>Which version of Stata is it tested against? <span aria-hidden="true"></span></summary>
    <p>The compatibility corpus is tested against recorded output from Stata 13.1.</p>
  </details>
  <details class="card">
    <summary>Do I need Stata installed? <span aria-hidden="true"></span></summary>
    <p>No. You can run supported do-files and read .dta files with opendo without a Stata installation or license.</p>
  </details>
  <details class="card">
    <summary>Does my data leave my machine? <span aria-hidden="true"></span></summary>
    <p>No. opendo runs locally and processes your data on your machine.</p>
  </details>
</section>
