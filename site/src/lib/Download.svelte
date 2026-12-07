<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte';
  import { releases } from './links';

  const platforms: { name: string; architecture: string; suffix: string; icon: IconName }[] = [
    { name: 'macOS', architecture: 'Apple Silicon', suffix: 'aarch64-apple-darwin', icon: 'screen' },
    { name: 'Windows', architecture: 'x86-64', suffix: 'x86_64-pc-windows-msvc.exe', icon: 'window' },
    { name: 'Linux', architecture: 'x86-64', suffix: 'x86_64-unknown-linux-gnu', icon: 'terminal' }
  ];
</script>

<section class="shell section" id="download" tabindex="-1" aria-labelledby="download-title">
  <div class="section-center">
    <h2 id="download-title">Download opendo</h2>
    <p>Download the CLI, desktop app, or both as standalone binaries.</p>
  </div>
  <div class="download-grid">
    {#each platforms as platform}
      <article class="download-card card">
        <Icon name={platform.icon} size={34} />
        <h3>{platform.name}</h3>
        <p>{platform.architecture}</p>
        <a class="button secondary" href={releases}>Download for {platform.name}</a>
        <details>
          <summary>Installation steps <span aria-hidden="true"></span></summary>
          <div class="install-content">
            <p>Choose a file from the latest release. <code>&lt;tag&gt;</code> is the release tag.</p>
            <ul>
              <li>CLI <code>{'opendo-<tag>-' + platform.suffix}</code></li>
              <li>Desktop app <code>{'opendo-gui-<tag>-' + platform.suffix}</code></li>
            </ul>
            {#if platform.name === 'Windows'}
              <p>Rename the files to <code>opendo.exe</code> and <code>opendo-gui.exe</code>, respectively. Run either executable from its directory in PowerShell with the <code>./</code> prefix, or place it in a directory on your <code>PATH</code>.</p>
            {:else}
              <p>Rename each file to <code>opendo</code> or <code>opendo-gui</code> as appropriate. Make it executable with <code>chmod +x opendo</code> or <code>chmod +x opendo-gui</code>. Run <code>./opendo</code> or <code>./opendo-gui</code> from the download directory, or move the binary to a directory on your <code>PATH</code>.</p>
            {/if}
          </div>
        </details>
      </article>
    {/each}
  </div>
</section>
