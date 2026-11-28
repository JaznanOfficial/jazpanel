# Security

HostMCP turns a Linux host into a remote MCP tool surface for AI clients. Treat it as **root-equivalent remote access** once OAuth succeeds.

## Threat model

- **Trusted operator** installs HostMCP on a machine they own.
- **Authenticated AI clients** (Claude, Cursor, ChatGPT, etc.) receive Bearer tokens after username/password OAuth and can run arbitrary shell commands and rewrite files as the `hostmcp` service user.
- If the installer left passwordless sudo enabled (default), the agent can escalate to root.

This is intentional for “full control of my VPS” workflows. It is **not** a multi-tenant product and **not** a sandbox.

## Hard requirements

1. **TLS in front** — daemon binds loopback only (`127.0.0.1:8787`). Expose only via Caddy/HTTPS with a real domain.
2. **Strong admin password** — single user; changing it revokes all sessions.
3. **Dedicated VPS** — do not put HostMCP on a machine with unrelated sensitive data you are unwilling to hand an LLM.
4. **Keep the binary updated** — watch GitHub Releases.

## What HostMCP does

- Passwords: Argon2id
- Tokens: stored as SHA-256 hashes; access ~24h, refresh ~30d
- `/mcp` is Bearer-only; unauthenticated calls get `401` + protected-resource metadata
- Tool calls are written to an SQLite audit log
- Origin header soft-check rejects non-https browser origins (CLI clients without Origin still work)

## What HostMCP does not do (v1)

- Command allowlists / approval gates
- Multi-user RBAC
- Isolation between concurrent agents (jobs share one service user)
- Guaranteed prompt-injection resistance (there is no general fix)

## Reporting

Open a private security advisory on the GitHub repository, or contact the maintainers. Please do not file public issues with exploit details until a fix is available.
