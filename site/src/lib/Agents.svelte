<script lang="ts">
  import { keyboardScroll } from './scroll';
  import { tickets } from './links';

  const config = {
    mcpServers: { opendo: { command: 'opendo', args: ['mcp'] } }
  };

  const request = {
    jsonrpc: '2.0',
    id: 1,
    method: 'tools/call',
    params: { name: 'run_do', arguments: { source: 'display 2 + 2' } }
  };

  const response = {
    jsonrpc: '2.0',
    id: 1,
    result: { content: [{ type: 'text', text: '. display 2 + 2\n4\n' }], isError: false }
  };
</script>

<section class="shell section agents" id="agents" tabindex="-1" aria-labelledby="agents-title">
  <div>
    <p class="eyebrow">Agents &amp; MCP</p>
    <h2 id="agents-title">Keep a session open between runs.</h2>
    <p>Start <code>opendo mcp</code> over standard input and output. Pass a do-file path or inline source to <code>run_do</code>. The server also exposes <code>describe</code>, <code>list</code>, and <code>export</code>.</p>
    <p>For a client that uses <code>mcpServers</code>, use this configuration. If the client cannot find <code>opendo</code> on your <code>PATH</code>, set <code>command</code> to the full executable path.</p>
    <figure class="code-panel card">
      <figcaption>MCP client configuration</figcaption>
      <div class="code-scroll" role="region" use:keyboardScroll aria-label="MCP client configuration JSON"><pre><code>{JSON.stringify(config, null, 2)}</code></pre></div>
    </figure>
  </div>
  <div>
    <div class="exchange card">
      <figure class="code-panel">
        <figcaption><code>run_do</code> request</figcaption>
        <div class="code-scroll" role="region" use:keyboardScroll aria-label="JSON-RPC request"><pre><code>{JSON.stringify(request, null, 2)}</code></pre></div>
      </figure>
      <figure class="code-panel">
        <figcaption>Response with printed output</figcaption>
        <div class="code-scroll" role="region" use:keyboardScroll aria-label="JSON-RPC response"><pre><code>{JSON.stringify(response, null, 2)}</code></pre></div>
      </figure>
    </div>
    <p class="secondary-text">The result carries printed text. Structured JSON results are planned in <a href={tickets}>T163</a>.</p>
  </div>
</section>
