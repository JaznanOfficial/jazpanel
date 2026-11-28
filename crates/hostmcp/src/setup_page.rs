use crate::config::Config;

pub fn render(config: &Config) -> String {
    let mcp = config.mcp_url();
    let base = &config.public_url;
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>HostMCP</title>
<style>
  :root {{ color-scheme: light dark; --bg:#0c1117; --fg:#e8eef5; --muted:#8b9aab; --accent:#3d9a6a; --card:#151c24; --line:#273241; }}
  * {{ box-sizing: border-box; }}
  body {{ margin:0; font-family: "IBM Plex Sans", ui-sans-serif, system-ui, sans-serif; background:
    radial-gradient(900px 500px at 80% -20%, #1a3d30 0%, transparent 50%),
    radial-gradient(700px 400px at -10% 40%, #1a2838 0%, transparent 45%),
    var(--bg); color: var(--fg); line-height:1.5; }}
  main {{ max-width: 760px; margin: 0 auto; padding: 48px 20px 80px; }}
  .brand {{ font-size: clamp(2.4rem, 6vw, 3.6rem); font-weight: 700; letter-spacing: -0.04em; margin: 0 0 8px; }}
  .lead {{ color: var(--muted); font-size: 1.1rem; margin: 0 0 28px; max-width: 36em; }}
  section {{ background: var(--card); border: 1px solid var(--line); border-radius: 14px; padding: 20px 22px; margin: 0 0 16px; }}
  h2 {{ margin: 0 0 10px; font-size: 1.05rem; }}
  p {{ margin: 0 0 10px; color: var(--muted); }}
  code, pre {{ font-family: "IBM Plex Mono", ui-monospace, monospace; font-size: 0.86rem; }}
  pre {{ background: #0c1117; border: 1px solid var(--line); border-radius: 10px; padding: 14px; overflow:auto; color: #c6d6c9; margin: 0; }}
  .url {{ color: var(--accent); word-break: break-all; }}
  .warn {{ border-color: #5a3a1a; background: #1a140c; }}
  .warn p {{ color: #d6b48a; }}
</style>
</head>
<body>
<main>
  <h1 class="brand">HostMCP</h1>
  <p class="lead">Remote MCP for this Linux host. Connect an AI client, sign in once with OAuth, then run shell and file tools here.</p>

  <section>
    <h2>MCP URL</h2>
    <p class="url"><code>{mcp}</code></p>
    <p>Public base: <code>{base}</code></p>
  </section>

  <section>
    <h2>Claude Code</h2>
    <pre>claude mcp add --transport http hostmcp {mcp}
# then run: /mcp  and complete browser OAuth</pre>
  </section>

  <section>
    <h2>Cursor</h2>
    <p>Settings → MCP → Add new remote server, or put this in <code>~/.cursor/mcp.json</code>:</p>
    <pre>{{
  "mcpServers": {{
    "hostmcp": {{
      "url": "{mcp}"
    }}
  }}
}}</pre>
    <p>Cursor will open the HostMCP login page for OAuth.</p>
  </section>

  <section>
    <h2>ChatGPT / other OAuth MCP clients</h2>
    <p>Add a custom remote MCP connector with URL <code>{mcp}</code>. The client discovers OAuth automatically via protected-resource metadata.</p>
  </section>

  <section class="warn">
    <h2>Security</h2>
    <p>HostMCP gives the connected agent shell access on this machine (including sudo if you enabled it at install). Use a dedicated VPS, strong password, and TLS only. See SECURITY.md.</p>
  </section>
</main>
</body>
</html>
"##
    )
}
