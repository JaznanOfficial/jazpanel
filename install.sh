#!/usr/bin/env bash
# HostMCP one-command installer (Debian/Ubuntu)
set -euo pipefail

REPO="${HOSTMCP_REPO:-JaznanOfficial/jazpanel}"
VERSION="${HOSTMCP_VERSION:-latest}"
DOMAIN="${DOMAIN:-}"
ADMIN_USER="${ADMIN_USER:-admin}"
ENABLE_SUDO="${ENABLE_SUDO:-yes}"
BIND="${HOSTMCP_BIND:-127.0.0.1:8787}"

red() { printf '\033[31m%s\033[0m\n' "$*"; }
green() { printf '\033[32m%s\033[0m\n' "$*"; }
bold() { printf '\033[1m%s\033[0m\n' "$*"; }

need_root() {
  if [[ "${EUID}" -ne 0 ]]; then
    red "Run as root: curl -fsSL ... | sudo bash"
    exit 1
  fi
}

detect_arch() {
  local m
  m="$(uname -m)"
  case "$m" in
    x86_64|amd64) echo "x86_64-unknown-linux-gnu" ;;
    aarch64|arm64) echo "aarch64-unknown-linux-gnu" ;;
    *) red "Unsupported architecture: $m"; exit 1 ;;
  esac
}

require_domain() {
  if [[ -z "$DOMAIN" ]]; then
    if [[ -t 0 ]]; then
      read -r -p "Domain for TLS (required, e.g. mcp.example.com): " DOMAIN
    fi
  fi
  if [[ -z "$DOMAIN" ]]; then
    red "DOMAIN is required. Example:"
    echo "  DOMAIN=mcp.example.com curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install.sh | sudo bash"
    exit 1
  fi
}

prompt_password() {
  if [[ -n "${HOSTMCP_PASSWORD:-}" ]]; then
    PASSWORD="$HOSTMCP_PASSWORD"
    return
  fi
  if [[ ! -t 0 ]]; then
    red "Set HOSTMCP_PASSWORD when running non-interactively."
    exit 1
  fi
  local p1 p2
  read -r -s -p "Admin password for ${ADMIN_USER}: " p1
  echo
  read -r -s -p "Confirm password: " p2
  echo
  if [[ -z "$p1" || "$p1" != "$p2" ]]; then
    red "Passwords empty or do not match"
    exit 1
  fi
  PASSWORD="$p1"
}

install_deps() {
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq curl ca-certificates debian-keyring debian-archive-keyring apt-transport-https
  if ! command -v caddy >/dev/null 2>&1; then
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' | tee /etc/apt/sources.list.d/caddy-stable.list >/dev/null
    apt-get update -qq
    apt-get install -y -qq caddy
  fi
}

download_binary() {
  local target arch_asset url tmp
  target="$(detect_arch)"
  mkdir -p /usr/local/bin /var/lib/hostmcp /etc/hostmcp

  if [[ "$VERSION" == "latest" ]]; then
    url="https://github.com/${REPO}/releases/latest/download/hostmcp-${target}"
  else
    url="https://github.com/${REPO}/releases/download/${VERSION}/hostmcp-${target}"
  fi

  tmp="$(mktemp)"
  bold "Downloading ${url}"
  if ! curl -fsSL -o "$tmp" "$url"; then
    red "Release binary not found. Building from source requires Rust; falling back to cargo install from this machine is not supported in the installer."
    red "Publish a GitHub Release first, or copy a locally built binary to /usr/local/bin/hostmcp"
    # Dev fallback: if a local binary exists next to the script runner's cwd, use it
    if [[ -x ./target/release/hostmcp ]]; then
      cp ./target/release/hostmcp /usr/local/bin/hostmcp
      chmod 755 /usr/local/bin/hostmcp
      green "Installed local ./target/release/hostmcp"
      return
    fi
    exit 1
  fi
  install -m 755 "$tmp" /usr/local/bin/hostmcp
  rm -f "$tmp"
}

setup_user() {
  if ! id hostmcp >/dev/null 2>&1; then
    useradd --system --home /var/lib/hostmcp --shell /usr/sbin/nologin hostmcp
  fi
  chown -R hostmcp:hostmcp /var/lib/hostmcp
  if [[ "$ENABLE_SUDO" == "yes" ]]; then
    echo 'hostmcp ALL=(ALL) NOPASSWD:ALL' >/etc/sudoers.d/hostmcp
    chmod 440 /etc/sudoers.d/hostmcp
    bold "Passwordless sudo enabled for hostmcp (full control)."
  fi
}

write_env() {
  cat >/etc/hostmcp/env <<EOF
HOSTMCP_DATA_DIR=/var/lib/hostmcp
HOSTMCP_BIND=${BIND}
HOSTMCP_PUBLIC_URL=https://${DOMAIN}
EOF
  chmod 640 /etc/hostmcp/env
  chown root:hostmcp /etc/hostmcp/env
}

write_unit() {
  cat >/etc/systemd/system/hostmcp.service <<'EOF'
[Unit]
Description=HostMCP remote MCP agent
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=hostmcp
Group=hostmcp
Environment=HOSTMCP_DATA_DIR=/var/lib/hostmcp
Environment=HOSTMCP_BIND=127.0.0.1:8787
EnvironmentFile=-/etc/hostmcp/env
ExecStart=/usr/local/bin/hostmcp serve
Restart=on-failure
RestartSec=3
NoNewPrivileges=false
ProtectSystem=full
ProtectHome=read-only
PrivateTmp=true
ReadWritePaths=/var/lib/hostmcp /tmp

[Install]
WantedBy=multi-user.target
EOF
}

write_caddy() {
  mkdir -p /etc/caddy
  cat >/etc/caddy/Caddyfile <<EOF
${DOMAIN} {
	encode gzip
	reverse_proxy ${BIND}
}
EOF
  systemctl enable --now caddy
  systemctl reload caddy || systemctl restart caddy
}

set_auth() {
  HOSTMCP_DATA_DIR=/var/lib/hostmcp HOSTMCP_PASSWORD="$PASSWORD" \
    /usr/local/bin/hostmcp set-auth "$ADMIN_USER" --password "$PASSWORD"
  # ensure db owned by service user
  chown -R hostmcp:hostmcp /var/lib/hostmcp
}

main() {
  need_root
  require_domain
  prompt_password
  install_deps
  download_binary
  setup_user
  write_env
  write_unit
  set_auth
  systemctl daemon-reload
  systemctl enable --now hostmcp
  write_caddy

  green "HostMCP is up."
  echo
  bold "Setup page:  https://${DOMAIN}/"
  bold "MCP URL:     https://${DOMAIN}/mcp"
  echo
  echo "Claude Code:"
  echo "  claude mcp add --transport http hostmcp https://${DOMAIN}/mcp"
  echo
  echo "Cursor (~/.cursor/mcp.json):"
  cat <<EOF
  {
    "mcpServers": {
      "hostmcp": { "url": "https://${DOMAIN}/mcp" }
    }
  }
EOF
  echo
  echo "Open the setup page, add the MCP URL in your client, and complete browser OAuth with user '${ADMIN_USER}'."
}

main "$@"
