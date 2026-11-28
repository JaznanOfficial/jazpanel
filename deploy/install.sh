#!/usr/bin/env bash
# HostMCP one-command installer (Debian/Ubuntu)
#
# Interactive:
#   curl -fsSL https://raw.githubusercontent.com/JaznanOfficial/jazpanel/main/install.sh | sudo bash
#
# With domain arg:
#   curl -fsSL ... | sudo bash -s -- mcp.example.com
#
# Non-interactive:
#   DOMAIN=mcp.example.com HOSTMCP_PASSWORD='...' curl -fsSL ... | sudo bash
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

# Read from the real terminal even when stdin is the curl pipe.
prompt() {
  local msg="$1"
  local __outvar="$2"
  local silent="${3:-0}"
  local __val=""

  if [[ -r /dev/tty ]]; then
    if [[ "$silent" == "1" ]]; then
      read -r -s -p "$msg" __val < /dev/tty
      printf '\n' > /dev/tty
    else
      read -r -p "$msg" __val < /dev/tty
    fi
  elif [[ -t 0 ]]; then
    if [[ "$silent" == "1" ]]; then
      read -r -s -p "$msg" __val
      echo
    else
      read -r -p "$msg" __val
    fi
  else
    return 1
  fi

  printf -v "$__outvar" '%s' "$__val"
}

need_root() {
  if [[ "${EUID}" -ne 0 ]]; then
    red "Run as root:"
    echo "  curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install.sh | sudo bash"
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

normalize_domain() {
  local d="$1"
  d="${d#"${d%%[![:space:]]*}"}"
  d="${d%"${d##*[![:space:]]}"}"
  d="${d#https://}"
  d="${d#http://}"
  d="${d%%/*}"
  d="${d%%:*}"
  printf '%s' "$d"
}

validate_domain() {
  local d="$1"
  if [[ -z "$d" ]]; then
    red "Domain must not be empty."
    return 1
  fi
  if [[ "$d" =~ [[:space:]] ]]; then
    red "Domain must not contain spaces: $d"
    return 1
  fi
  if [[ "$d" =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ || "$d" =~ : ]]; then
    red "Use a DNS name for Let's Encrypt, not a bare IP: $d"
    return 1
  fi
  if [[ ! "$d" =~ ^[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?)+$ ]]; then
    red "Domain looks invalid: $d"
    echo "Example: mcp.example.com"
    return 1
  fi
  return 0
}

require_domain() {
  # 1) positional arg  2) DOMAIN env  3) interactive /dev/tty
  if [[ -n "${1:-}" ]]; then
    DOMAIN="$1"
  fi

  if [[ -z "$DOMAIN" ]]; then
    if ! prompt "Domain / subdomain for TLS (e.g. mcp.example.com): " DOMAIN; then
      red "Domain is required. Use one of:"
      echo "  curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install.sh | sudo bash"
      echo "  curl -fsSL ... | sudo bash -s -- mcp.example.com"
      echo "  DOMAIN=mcp.example.com curl -fsSL ... | sudo bash"
      exit 1
    fi
  fi

  DOMAIN="$(normalize_domain "$DOMAIN")"
  if ! validate_domain "$DOMAIN"; then
    exit 1
  fi
  bold "Using domain: ${DOMAIN}"
}

prompt_admin_user() {
  if [[ -n "${ADMIN_USER_SET:-}" ]]; then
    return
  fi
  # Only prompt when ADMIN_USER was left at default and we have a TTY.
  local entered=""
  if prompt "Admin username [${ADMIN_USER}]: " entered; then
    if [[ -n "$entered" ]]; then
      ADMIN_USER="$entered"
    fi
  fi
  if [[ -z "$ADMIN_USER" ]]; then
    red "Admin username must not be empty."
    exit 1
  fi
}

prompt_password() {
  if [[ -n "${HOSTMCP_PASSWORD:-}" ]]; then
    PASSWORD="$HOSTMCP_PASSWORD"
    return
  fi

  local p1="" p2=""
  if ! prompt "Admin password for ${ADMIN_USER}: " p1 1; then
    red "Set HOSTMCP_PASSWORD when running non-interactively."
    exit 1
  fi
  if ! prompt "Confirm password: " p2 1; then
    red "Set HOSTMCP_PASSWORD when running non-interactively."
    exit 1
  fi
  if [[ -z "$p1" || "$p1" != "$p2" ]]; then
    red "Passwords empty or do not match"
    exit 1
  fi
  PASSWORD="$p1"
}

install_deps() {
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq curl ca-certificates debian-keyring debian-archive-keyring apt-transport-https gnupg
  if ! command -v caddy >/dev/null 2>&1; then
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' | tee /etc/apt/sources.list.d/caddy-stable.list >/dev/null
    apt-get update -qq
    apt-get install -y -qq caddy
  fi
}

download_binary() {
  local target url tmp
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
    red "Release binary not found. Publish a GitHub Release first, or copy a locally built binary to /usr/local/bin/hostmcp"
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
  chown -R hostmcp:hostmcp /var/lib/hostmcp
}

main() {
  need_root
  if printenv ADMIN_USER >/dev/null 2>&1; then
    ADMIN_USER_SET=1
  fi

  require_domain "${1:-}"
  prompt_admin_user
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
