<script lang="ts">
  import { github, readme, releases } from './links';
</script>

<footer class="footer">
  <div class="shell">
    <div class="footer-top">
      <a class="wordmark" href="#top">opendo</a>
      <nav aria-label="Footer">
        <a href={readme + 'usage'}>Usage</a>
        <a href={readme + 'roadmap'}>Roadmap</a>
        <a href={releases}>Releases</a>
        <a href={github}>GitHub</a>
      </nav>
    </div>
    <p>Stata is a registered trademark of StataCorp LLC; opendo is not affiliated with or endorsed by StataCorp.</p>
  </div>
</footer>
