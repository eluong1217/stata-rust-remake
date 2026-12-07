<script lang="ts">
  import Agents from '$lib/Agents.svelte';
  import Architecture from '$lib/Architecture.svelte';
  import Benchmarks from '$lib/Benchmarks.svelte';
  import Download from '$lib/Download.svelte';
  import Faq from '$lib/Faq.svelte';
  import Features from '$lib/Features.svelte';
  import Footer from '$lib/Footer.svelte';
  import Formats from '$lib/Formats.svelte';
  import Hero from '$lib/Hero.svelte';
  import Nav from '$lib/Nav.svelte';

  const title = 'opendo — Run do-files without a license';
  const description = 'Run do-files and read .dta files without a Stata license, built for agents. Use opendo from the command line, the desktop app, or an MCP client.';
</script>

<svelte:head>
  <title>{title}</title>
  <meta name="description" content={description} />
  <meta property="og:type" content="website" />
  <meta property="og:site_name" content="opendo" />
  <meta property="og:title" content={title} />
  <meta property="og:description" content={description} />
  <meta name="twitter:card" content="summary" />
  <meta name="twitter:title" content={title} />
  <meta name="twitter:description" content={description} />
</svelte:head>

<div id="top">
  <Nav />
  <main id="main" tabindex="-1">
    <Hero />
    <Benchmarks />
    <Features />
    <Agents />
    <Formats />
    <Architecture />
    <Download />
    <Faq />
  </main>
  <Footer />
</div>
