<script lang="ts">
  import { page } from '$app/state';
</script>

<svelte:head>
  <title>{page.status === 404 ? 'Page not found' : 'Error'} | opendo</title>
  <meta name="robots" content="noindex" />
</svelte:head>

<main class="shell error-page">
  <a href="/" class="wordmark">opendo</a>
  <p class="eyebrow">{page.status}</p>
  <h1>{page.status === 404 ? 'Page not found' : 'Something went wrong'}</h1>
  <a href="/" class="button primary">Back to opendo</a>
</main>
