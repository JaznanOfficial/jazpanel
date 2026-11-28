# MCP Server Guide

`jazpanel-mcp` exposes fleet introspection and mutating tools to AI agents over the
[Model Context Protocol](https://modelcontextprotocol.io) — the same REST API an
operator uses in the panel, reachable over Streamable HTTP.

Every tool is a thin proxy onto the existing REST API — no new business logic and
no new permissions model. Mutating tools require `confirm=true`.

## Concepts

- **A 4th binary**: `jazpanel-mcp` ships alongside `jazpanel-api`, `jazpanel-agent`
  and the `jazpanel` CLI, but is **not running by default** — opt-in only.
- **Its own API key**: authenticates the same way the CLI does — a `jp_`
  key minted from **My Account → API Keys** (or via **Admin → MCP → Enable**).
- **Streamable HTTP only**: no stdio transport. Nginx proxies `/mcp` alongside
  `/api` and `/agent`.
- **Attributed audit trail**: MCP-originated actions are recorded in the panel
  security audit log, tagged with the key that made them.
- **Not a shell**: tools call the panel API only. There is no raw terminal /
  arbitrary `exec` tool — use the in-panel Terminal for interactive shell access.

## Setup (recommended)

1. Open **Admin → MCP** and click **Enable MCP**.
2. Copy the `jp_` key shown once and the Cursor / Claude Desktop client config.
3. Point your MCP client at `https://<your-panel-domain>/mcp` with
   `Authorization: Bearer jp_…`.

That flow mints the key, writes `/etc/jazpanel/mcp.token`, and runs
`systemctl enable --now jazpanel-mcp`.

### Manual setup

1. Mint a key under My Account → API Keys.
2. Save it:
   ```
   echo 'jp_...' > /etc/jazpanel/mcp.token
   chown root:root /etc/jazpanel/mcp.token
   chmod 600 /etc/jazpanel/mcp.token
   ```
3. `systemctl enable --now jazpanel-mcp`

### Bind mode

Default (`loopback`) binds to `127.0.0.1`, reachable only through nginx.
Advanced `direct` mode: set `LISTEN_ADDR` in `/etc/jazpanel/mcp.env`.

## Deploying Nod via MCP

Nod is a **service installer** (like Redis), not a generic Compose stack (stacks
correctly refuse `docker.sock`).

1. `install_service` with `service=nod`, optional `body={"domain":"nod.example.com"}`, `confirm=true`
2. `create_site` with `runtime=proxy`, `proxy_port=4310`, your domain, `confirm=true`
3. `issue_ssl` for that site, `confirm=true`

Do **not** use Nod’s Compose `https` profile — it binds host ports 80/443 and
fights the panel’s nginx.

## Tool catalogue

Live `tools/list` against your instance is authoritative. Highlights:

**Reads** — sites, apps, databases, monitors, alerts, security, DNS, mail, stacks, settings (admin), etc.

**Writes** (all require `confirm=true`) — `create_site`, `delete_site`, `issue_ssl`,
`create_stack`, `delete_stack`, `start_stack`, `stop_stack`, `deploy_template`,
`start_app` / `stop_app` / `restart_app` / `delete_app`,
`install_service` / `uninstall_service`, `get_services_status`.

## Security notes

- Key model is the same as any other `jp_` API key (account-scoped).
- Revoke a key from My Account → API Keys; the MCP server fails closed on the next call.
- Disable on **Admin → MCP** stops the unit but does not revoke the key.
- Destructive tools refuse unless `confirm=true`.
