<script lang="ts" module>
  export type IconName = keyof typeof paths;

  const paths = {
    terminal: 'M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm3 5 3 3-3 3m6 0h4',
    network: 'M8 12H5m9-2 4-4m-4 8 4 4m-7-3v4m4-7a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM5 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm17-8a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm0 16a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm-9 1a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z',
    table: 'M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm-2 5h20M2 14h20M9 9v11m6-11v11',
    file: 'M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9Zm0 0v7h7M8 13h8m-8 4h6',
    chart: 'M3 3v18h18M7 16l12-9M8 12h.01M12 10h.01M16 14h.01M20 4h.01',
    screen: 'M4 3h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Zm8 16v3m-5 0h10',
    shield: 'M12 22S4 18 4 11V5l8-3 8 3v6c0 7-8 11-8 11Zm-3-10 2 2 4-4',
    download: 'M12 3v12m-4-4 4 4 4-4M4 16v4h16v-4',
    menu: 'M3 6h18M3 12h18M3 18h18',
    window: 'M3 3h18v18H3Zm0 6h18M9 9v12',
    check: 'm5 12 4 4L19 6'
  };
</script>

<script lang="ts">
  let { name, size = 24 }: { name: IconName; size?: number } = $props();
</script>

<svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
  <path d={paths[name]} />
</svg>
