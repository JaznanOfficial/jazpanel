use crate::config::Config;

pub fn shared_css() -> &'static str {
    r#"
:root {
  --ink:#14201a; --muted:#5a6b62; --line:#d5ddd7; --paper:#f3f6f2; --card:#fff;
  --accent:#1f7a4d; --accent-ink:#0d3d26; --warn-bg:#faf4ea; --warn-line:#e0c99a; --warn-ink:#6a4e1e;
  --code-bg:#eef2ee; --danger:#b42318;
  --sans:"Source Sans 3",ui-sans-serif,system-ui,sans-serif;
  --display:"Fraunces",Georgia,serif;
  --mono:"IBM Plex Mono",ui-monospace,monospace;
}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;font-family:var(--sans);color:var(--ink);background:
  radial-gradient(900px 480px at 100% -10%,rgba(31,122,77,.14),transparent 55%),
  radial-gradient(700px 420px at -10% 20%,rgba(20,50,70,.08),transparent 50%),
  linear-gradient(180deg,#eef3ef 0%,var(--paper) 42%,#e8eee9 100%);line-height:1.55}
main{max-width:560px;margin:0 auto;padding:48px 20px 64px}
.brand{font-family:var(--display);font-size:clamp(2.4rem,8vw,3.4rem);font-weight:700;letter-spacing:-.04em;margin:0 0 8px;line-height:1}
.lead{color:var(--muted);margin:0 0 24px;font-size:1.08rem}
.card{background:var(--card);border:1px solid var(--line);border-radius:16px;padding:22px;box-shadow:0 18px 40px rgba(20,32,26,.06)}
h2{margin:0 0 12px;font-family:var(--display);font-size:1.25rem;font-weight:600}
h3{margin:18px 0 8px;font-size:1rem}
label{display:block;font-size:.85rem;color:var(--muted);margin:12px 0 6px}
input{width:100%;padding:11px 12px;border-radius:10px;border:1px solid var(--line);background:#f8faf8;color:var(--ink);font:inherit}
input:focus{outline:2px solid rgba(31,122,77,.35);border-color:var(--accent)}
.actions{display:flex;gap:10px;margin-top:18px}
button,.btn{appearance:none;border:0;border-radius:10px;padding:11px 16px;font:600 .95rem var(--sans);cursor:pointer;text-decoration:none;display:inline-flex;align-items:center;justify-content:center}
button.primary,.btn.primary{background:var(--accent);color:#f4faf6;flex:1}
button.primary:hover,.btn.primary:hover{background:var(--accent-ink)}
button.ghost,.btn.ghost{background:transparent;border:1px solid var(--line);color:var(--ink)}
.err{color:var(--danger);margin:0 0 10px;font-size:.92rem}
.ok{color:var(--accent);margin:0 0 10px;font-size:.92rem}
.muted{color:var(--muted);font-size:.95rem}
code,pre{font-family:var(--mono);font-size:.84rem}
code{background:var(--code-bg);padding:.1em .35em;border-radius:5px;color:var(--accent-ink)}
.cmd{position:relative;margin:0 0 12px}
.cmd pre,pre.plain{margin:0;padding:14px 16px;padding-right:72px;background:#151c18;border-radius:12px;color:#d5e3d9;white-space:pre-wrap;word-break:break-word;overflow:auto}
pre.plain{padding-right:16px}
.copy{position:absolute;top:8px;right:8px;border:1px solid #334139;background:#1c2620;color:#a8b9af;border-radius:8px;padding:6px 10px;font:600 .75rem var(--sans);cursor:pointer}
.warn{background:var(--warn-bg);border:1px solid var(--warn-line);border-radius:12px;padding:14px;color:var(--warn-ink);margin-top:14px}
.grid{display:grid;gap:10px}
.stat{padding:12px;border:1px solid var(--line);border-radius:12px;background:#f8faf8}
.stat strong{display:block;font-size:.8rem;color:var(--muted);font-weight:600;margin-bottom:4px}
a{color:var(--accent)}
"#
}

fn shell(title: &str, body: &str) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title}</title>
<link rel="preconnect" href="https://fonts.googleapis.com"/>
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin/>
<link href="https://fonts.googleapis.com/css2?family=Fraunces:opsz,wght@9..144,600;9..144,700&family=Source+Sans+3:wght@400;500;600&family=IBM+Plex+Mono:wght@400;500&display=swap" rel="stylesheet"/>
<style>{css}</style>
</head>
<body>
{body}
<script>
document.querySelectorAll('[data-copy]').forEach(btn=>{{
  btn.addEventListener('click',async()=>{{
    const el=document.getElementById(btn.getAttribute('data-copy'));
    if(!el) return;
    try{{
      await navigator.clipboard.writeText(el.textContent.trim());
      const t=btn.textContent; btn.textContent='Copied';
      setTimeout(()=>btn.textContent=t,1200);
    }}catch{{}}
  }});
}});
</script>
</body>
</html>
"##,
        title = title,
        css = shared_css(),
        body = body
    )
}

pub fn setup_html(error: Option<&str>) -> String {
    let err = error
        .map(|e| format!(r#"<p class="err">{e}</p>"#))
        .unwrap_or_default();
    shell(
        "HostMCP setup",
        &format!(
            r#"
<main>
  <h1 class="brand">HostMCP</h1>
  <p class="lead">Create the admin account for this server. After that you can connect AI clients over MCP.</p>
  <form class="card" method="post" action="/setup">
    <h2>Create admin</h2>
    {err}
    <label for="username">Username</label>
    <input id="username" name="username" autocomplete="username" required autofocus/>
    <label for="password">Password</label>
    <input id="password" name="password" type="password" autocomplete="new-password" required minlength="8"/>
    <label for="password2">Confirm password</label>
    <input id="password2" name="password2" type="password" autocomplete="new-password" required minlength="8"/>
    <div class="actions"><button class="primary" type="submit">Create account</button></div>
  </form>
</main>
"#
        ),
    )
}

pub fn login_html(error: Option<&str>) -> String {
    let err = error
        .map(|e| format!(r#"<p class="err">{e}</p>"#))
        .unwrap_or_default();
    shell(
        "HostMCP login",
        &format!(
            r#"
<main>
  <h1 class="brand">HostMCP</h1>
  <p class="lead">Sign in to the console on this server.</p>
  <form class="card" method="post" action="/login">
    <h2>Sign in</h2>
    {err}
    <label for="username">Username</label>
    <input id="username" name="username" autocomplete="username" required autofocus/>
    <label for="password">Password</label>
    <input id="password" name="password" type="password" autocomplete="current-password" required/>
    <div class="actions"><button class="primary" type="submit">Sign in</button></div>
  </form>
</main>
"#
        ),
    )
}

pub fn console_html(config: &Config, username: &str, flash: Option<&str>) -> String {
    let mcp = config.mcp_url();
    let base = &config.public_url;
    let flash = flash
        .map(|m| format!(r#"<p class="ok">{m}</p>"#))
        .unwrap_or_default();
    let claude = format!("claude mcp add --transport http hostmcp {mcp}");
    let cursor = format!(
        "{{\n  \"mcpServers\": {{\n    \"hostmcp\": {{\n      \"url\": \"{mcp}\"\n    }}\n  }}\n}}"
    );
    let domain_hint = base
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split(':')
        .next()
        .unwrap_or("");

    shell(
        "HostMCP console",
        &format!(
            r#"
<main style="max-width:720px">
  <h1 class="brand">HostMCP</h1>
  <p class="lead">Signed in as <code>{username}</code>. Connect an AI client with OAuth, or manage this server below.</p>
  {flash}

  <section class="card" style="margin-bottom:14px">
    <h2>MCP URL</h2>
    <div class="cmd"><pre id="mcp-url">{mcp}</pre><button type="button" class="copy" data-copy="mcp-url">Copy</button></div>
    <p class="muted">Public base: <code>{base}</code></p>
  </section>

  <section class="card" style="margin-bottom:14px">
    <h2>Connect</h2>
    <h3>Claude Code</h3>
    <div class="cmd"><pre id="claude-cmd">{claude}</pre><button type="button" class="copy" data-copy="claude-cmd">Copy</button></div>
    <p class="muted">Then run <code>/mcp</code> and complete browser OAuth.</p>
    <h3>Cursor</h3>
    <div class="cmd"><pre id="cursor-cmd">{cursor}</pre><button type="button" class="copy" data-copy="cursor-cmd">Copy</button></div>
  </section>

  <section class="card" style="margin-bottom:14px">
    <h2>Status</h2>
    <div class="grid">
      <div class="stat"><strong>Bind</strong><code>{bind}</code></div>
      <div class="stat"><strong>Version</strong><code>{version}</code></div>
    </div>
  </section>

  <section class="card" style="margin-bottom:14px">
    <h2>Public URL / domain</h2>
    <p class="muted">Set this to the URL clients should use (for example <code>https://mcp.example.com</code>). HTTPS still needs Caddy or another reverse proxy in front.</p>
    <form method="post" action="/console/public-url">
      <label for="public_url">Public URL</label>
      <input id="public_url" name="public_url" value="{base}" required/>
      <div class="actions"><button class="primary" type="submit">Save</button></div>
    </form>
    <div class="warn">
      Example Caddyfile for domain <code>{domain_hint}</code>:<br/>
      <code>{domain_hint} {{ reverse_proxy 127.0.0.1:8787 }}</code>
      <br/>Then point HOSTMCP_BIND at loopback and restart hostmcp.
    </div>
  </section>

  <section class="card" style="margin-bottom:14px">
    <h2>Change password</h2>
    <form method="post" action="/console/password">
      <label for="new_password">New password</label>
      <input id="new_password" name="password" type="password" autocomplete="new-password" required minlength="8"/>
      <label for="new_password2">Confirm</label>
      <input id="new_password2" name="password2" type="password" autocomplete="new-password" required minlength="8"/>
      <div class="actions"><button class="primary" type="submit">Update password</button></div>
    </form>
  </section>

  <section class="card">
    <h2>Sessions</h2>
    <form method="post" action="/console/revoke" style="display:inline">
      <button class="ghost" type="submit">Revoke all MCP tokens</button>
    </form>
    <form method="post" action="/logout" style="display:inline;margin-left:8px">
      <button class="ghost" type="submit">Sign out</button>
    </form>
  </section>
</main>
"#,
            username = html_escape(username),
            flash = flash,
            mcp = html_escape(&mcp),
            base = html_escape(base),
            claude = html_escape(&claude),
            cursor = html_escape(&cursor),
            bind = html_escape(&config.bind),
            version = env!("CARGO_PKG_VERSION"),
            domain_hint = html_escape(domain_hint),
        ),
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
