<script lang="ts">
  import Icon from './Icon.svelte';

  const formats = [
    { name: '.dta', description: 'Read 113–115 and 117–119. Write 117–119 via the library or 117 with save.' },
    { name: 'CSV / delimited', description: 'Import and export delimited text.' },
    { name: 'Excel import', description: 'Read spreadsheets with import excel.' },
    { name: 'Fixed-width text', description: 'Read with infix and inline column specifications.' },
    { name: 'Parquet', description: 'Export .dta datasets from the CLI.' },
    { name: 'Excel export', roadmap: true },
    { name: 'SAS XPORT', roadmap: true },
    { name: 'SAS', roadmap: true },
    { name: 'SPSS', roadmap: true }
  ];
</script>

<section class="shell section" id="formats" tabindex="-1" aria-labelledby="formats-title">
  <h2 id="formats-title">Same inputs as Stata</h2>
  <p class="section-intro">Use the same <code>.do</code> and <code>.dta</code> inputs as Stata for supported workflows.</p>
  <ul class="format-grid">
    {#each formats as format}
      <li class="format card" class:planned={format.roadmap}>
        <div class="format-top">
          <Icon name="file" size={23} />
          {#if format.roadmap}
            <span class="badge">Roadmap</span>
          {:else}
            <span class="badge supported"><Icon name="check" size={13} /> Supported</span>
          {/if}
        </div>
        <h3>{format.name}</h3>
        {#if format.description}<p>{format.description}</p>{/if}
      </li>
    {/each}
  </ul>
</section>
