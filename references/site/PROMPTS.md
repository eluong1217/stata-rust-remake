# Website design reference prompts (T173)

Design references for the T174 website, generated with Antigravity (Gemini image model). They guide layout, spacing, colour and type only; they are not shown on the site. Their text, version numbers, install methods and claims are image-model inventions: take all wording and numbers from README.md. landing-middle.jpg was not produced; build the middle sections from its prompt in the style of the other three.

Shared style for every image:

> High-fidelity web design mockup screenshot of a modern open-source developer tool landing page for "opendo", a fast data-analysis engine written in Rust. Dark theme: near-black navy background (#0b1220), teal (#2dd4bf) primary accent, amber (#f59e0b) secondary accent, soft glows, subtle grid texture, rounded cards with thin borders, Inter-style sans-serif headings, monospace code blocks. Clean, generous spacing, crisp and readable. Use the wordmark "opendo" only; no other logos or brand marks.

| File | Content |
|---|---|
| landing-top.jpg | Desktop 1440px wide, top of page: sticky nav bar (wordmark "opendo" left; links Features, Agents, Formats, Under the hood, FAQ; a teal "Download" button right). Hero: big headline "Run do-files without a license. Built for agents.", a one-line subheading, two buttons (Download, View on GitHub), and on the right a terminal window showing a short do-file run with output. Below the hero a stats strip of four large numbers with small captions (startup 0.03 s, collapse ~15x faster, sort ~2x faster, MIT / Apache-2.0). |
| landing-middle.jpg | Desktop 1440px wide, middle of page: a "Features" bento grid of six cards with simple line icons and short titles (MCP server, .dta 113-119, Excel and CSV, Regression and margins, Desktop app, Clean-room tested). Then an "Agents" section split in two: left text explaining the MCP server, right a code block with a JSON request calling run_do and a JSON result. Then a "Same inputs" grid of file-format tiles (.dta, CSV, Excel, fixed-width, Parquet supported; SAS, SPSS marked "roadmap" in a muted badge). |
| landing-bottom.jpg | Desktop 1440px wide, bottom of page: an "Under the hood" diagram of stacked rounded boxes connected by lines (dta, data, lang, eval, commands, estimate, output, then cli, gui on top). A download section with three platform cards (macOS, Windows, Linux) each with a button. An FAQ accordion with four collapsed questions. A slim footer with links and a small line of legal text. |
| mobile.jpg | Phone 390px wide, full-height scroll view of the same landing page stacked vertically: compact nav with a menu icon, hero headline and buttons, terminal card, stats as a 2x2 grid, feature cards in one column. |
