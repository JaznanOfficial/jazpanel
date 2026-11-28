# HostMCP

**One-command remote MCP for your Linux server.**

Install on a VPS, get an HTTPS MCP URL, connect Claude / Cursor / ChatGPT with one-click OAuth, and let the agent use shell + filesystem tools on that host.

```bash
curl -fsSL https://raw.githubusercontent.com/JaznanOfficial/jazpanel/main/install.sh | sudo bash
```

The installer asks for your domain, admin username, and password. Open `https://YOUR_DOMAIN/` for the on-server setup page and MCP URL (`https://YOUR_DOMAIN/mcp`).

Full install guide: [jaznanofficial.github.io/jazpanel](https://jaznanofficial.github.io/jazpanel/)

## What it is

HostMCP is a single Rust binary that runs **on** the server (agent-on-host). It is not a laptop SSH MCP that dials out. AI clients talk Streamable HTTP MCP to `/mcp` after OAuth 2.1 (PKCE).

### Tools

| Tool | Purpose |
|------|---------|
| `shell` | Run `/bin/bash -lc` commands (inline or background jobs) |
| `fs` | `read` / `write` / `list` / `stat` / `mkdir` / `rm` |
| `job` | `poll` / `list` / `kill` background shell jobs |

## Connect

### Claude Code

```bash
claude mcp add --transport http hostmcp https://YOUR_DOMAIN/mcp
```

Then `/mcp` and complete browser login.

### Cursor

Add to `~/.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "hostmcp": {
      "url": "https://YOUR_DOMAIN/mcp"
    }
  }
}
```

### ChatGPT / other remote MCP clients

Create a custom connector with URL `https://YOUR_DOMAIN/mcp`. Clients discover OAuth via `/.well-known/oauth-protected-resource/mcp`.

## Manual install

```bash
# binary from releases → /usr/local/bin/hostmcp
export HOSTMCP_DATA_DIR=/var/lib/hostmcp
export HOSTMCP_BIND=127.0.0.1:8787
export HOSTMCP_PUBLIC_URL=https://YOUR_DOMAIN
hostmcp set-auth admin
hostmcp serve
```

Put Caddy (or another reverse proxy) in front with TLS. See [`deploy/Caddyfile.example`](deploy/Caddyfile.example) and [`deploy/hostmcp.service`](deploy/hostmcp.service).

## Develop

```bash
cargo build -p hostmcp
HOSTMCP_DATA_DIR=./data HOSTMCP_PUBLIC_URL=http://127.0.0.1:8787 \
  cargo run -p hostmcp -- set-auth admin --password 'devpass'
HOSTMCP_DATA_DIR=./data HOSTMCP_PUBLIC_URL=http://127.0.0.1:8787 \
  cargo run -p hostmcp -- serve
```

## Security

This grants an AI agent shell access on the machine (passwordless sudo is enabled by the installer by default). Read [SECURITY.md](SECURITY.md).

## License

MIT
