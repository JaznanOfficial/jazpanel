# HostMCP

**One-command remote MCP for your Linux server.**

```bash
curl -fsSL https://raw.githubusercontent.com/JaznanOfficial/jazpanel/main/install.sh | sudo bash
```

Open `http://YOUR_SERVER_IP:8787`, create an admin account in the browser, then connect Claude, Cursor, or ChatGPT to the MCP URL shown in the console.

Setup guide: [jaznanofficial.github.io/jazpanel](https://jaznanofficial.github.io/jazpanel/)

## What it is

HostMCP is a Rust binary that runs on the server. AI clients talk Streamable HTTP MCP at `/mcp` after OAuth 2.1 (PKCE).

### Tools

| Tool | Purpose |
|------|---------|
| `shell` | Run `/bin/bash -lc` commands (inline or background jobs) |
| `fs` | `read` / `write` / `list` / `stat` / `mkdir` / `rm` |
| `job` | `poll` / `list` / `kill` background shell jobs |

## Connect

After install, the console shows copy-paste commands. Typical shapes:

### Claude Code

```bash
claude mcp add --transport http hostmcp http://YOUR_SERVER_IP:8787/mcp
```

Then `/mcp` and complete browser login.

### Cursor

```json
{
  "mcpServers": {
    "hostmcp": {
      "url": "http://YOUR_SERVER_IP:8787/mcp"
    }
  }
}
```

## Manual / develop

```bash
cargo build -p hostmcp --release
export HOSTMCP_DATA_DIR=./data
export HOSTMCP_BIND=0.0.0.0:8787
export HOSTMCP_PUBLIC_URL=http://127.0.0.1:8787
./target/release/hostmcp serve
```

Open the setup UI, create admin, then connect clients. For production HTTPS, put Caddy in front and set `HOSTMCP_PUBLIC_URL` (also editable in the console).

## Security

An authenticated AI client gets shell access on the machine (passwordless sudo is enabled by the installer by default). Read [SECURITY.md](SECURITY.md).

## License

MIT
