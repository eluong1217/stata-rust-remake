# opendo website

## Develop locally

Install Bun and Node.js 22.12 or later. From the repository root, run the following commands.

```sh
cd site
bun install
bun run dev
```

Check types and accessibility warnings, build the static site, and preview the build.

```sh
bun run check
bun run build
bun run preview
```

## Deploy on Cloudflare

In the Cloudflare dashboard, go to **Workers & Pages > Create > Import a repository** and connect the GitHub repository. Set the following options for the Worker build.

| Setting | Value |
| --- | --- |
| Worker name | `opendo-site` |
| Root directory | `site` |
| Build command | `bun install && bun run build` |
| Deploy command | `npx wrangler deploy` |

Wrangler serves `site/build/` as static assets and uses `404.html` for missing pages. [Cloudflare Workers static asset routing](https://developers.cloudflare.com/workers/static-assets/routing/static-site-generation/)
