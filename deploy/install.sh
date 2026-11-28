#!/usr/bin/env bash
# HostMCP one-command installer (Debian/Ubuntu)
# Fresh install, or in-place update when a newer release is available.
# No prompts. Open http://SERVER_IP:8787 after install to create admin.
set -euo pipefail

REPO="${HOSTMCP_REPO:-JaznanOfficial/jazpanel}"
VERSION="${HOSTMCP_VERSION:-latest}"
BIND="${HOSTMCP_BIND:-0.0.0.0:8787}"
PORT="${HOSTMCP_PORT:-8787}"
ENABLE_SUDO="${ENABLE_SUDO:-yes}"

# ANSI
CYAN=$'\033[38;2;110;180;255m'
GREY=$'\033[38;2;140;150;165m'
DIM=$'\033[38;2;90;100;115m'
BOLD=$'\033[1m'
RESET=$'\033[0m'

red() { printf '\033[31m%s\033[0m\n' "$*"; }
green() { printf '\033[32m%s\033[0m\n' "$*"; }
info() { printf '%s%s%s\n' "$GREY" "$*" "$RESET"; }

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

detect_ip() {
  local ip=""
  if command -v ip >/dev/null 2>&1; then
    ip="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src"){print $(i+1); exit}}' || true)"
  fi
  if [[ -z "$ip" ]]; then
    ip="$(hostname -I 2>/dev/null | tr ' ' '\n' | awk '!/^127\./ && !/^169\.254\./ && NF{print; exit}' || true)"
  fi
  if [[ -z "$ip" ]]; then
    ip="SERVER_IP"
  fi
  printf '%s' "$ip"
}

normalize_ver() {
  # strip leading v / whitespace
  printf '%s' "${1#v}" | tr -d '[:space:]'
}

installed() {
  [[ -x /usr/local/bin/hostmcp ]]
}

local_version() {
  if ! installed; then
    echo ""
    return
  fi
  /usr/local/bin/hostmcp version 2>/dev/null | awk '{print $2}' || true
}

# Resolve the release tag we should install (with leading v when from GitHub).
resolve_target_tag() {
  if [[ "$VERSION" != "latest" ]]; then
    printf '%s' "$VERSION"
    return
  fi
  local tag
  tag="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    | head -n1 || true)"
  if [[ -z "$tag" ]]; then
    red "Could not resolve latest release from GitHub"
    exit 1
  fi
  printf '%s' "$tag"
}

install_deps() {
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq curl ca-certificates
}

download_binary() {
  local target url tmp tag
  target="$(detect_arch)"
  tag="$1"
  mkdir -p /usr/local/bin /var/lib/hostmcp /etc/hostmcp

  if [[ "$tag" == "latest" ]]; then
    url="https://github.com/${REPO}/releases/latest/download/hostmcp-${target}"
  else
    url="https://github.com/${REPO}/releases/download/${tag}/hostmcp-${target}"
  fi

  tmp="$(mktemp)"
  echo "Downloading ${url}"
  if ! curl -fsSL -o "$tmp" "$url"; then
    red "Release binary not found at ${url}"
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
  fi
}

write_env() {
  # Preserve existing PUBLIC_URL / bind on updates so domain setups survive.
  if [[ -f /etc/hostmcp/env ]]; then
    # shellcheck disable=SC1091
    source /etc/hostmcp/env
    PUBLIC_URL="${HOSTMCP_PUBLIC_URL:-}"
    DETECTED_IP="$(detect_ip)"
    if [[ -n "$PUBLIC_URL" ]]; then
      return
    fi
  fi

  local ip public
  ip="$(detect_ip)"
  public="http://${ip}:${PORT}"
  cat >/etc/hostmcp/env <<EOF
HOSTMCP_DATA_DIR=/var/lib/hostmcp
HOSTMCP_BIND=${BIND}
HOSTMCP_PUBLIC_URL=${public}
EOF
  chmod 640 /etc/hostmcp/env
  chown root:hostmcp /etc/hostmcp/env
  PUBLIC_URL="$public"
  DETECTED_IP="$ip"
}

load_public_url() {
  PUBLIC_URL=""
  DETECTED_IP="$(detect_ip)"
  if [[ -f /etc/hostmcp/env ]]; then
    # shellcheck disable=SC1091
    source /etc/hostmcp/env
    PUBLIC_URL="${HOSTMCP_PUBLIC_URL:-}"
  fi
  if [[ -z "$PUBLIC_URL" ]]; then
    PUBLIC_URL="http://${DETECTED_IP}:${PORT}"
  fi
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
Environment=HOSTMCP_BIND=0.0.0.0:8787
EnvironmentFile=-/etc/hostmcp/env
ExecStart=/usr/local/bin/hostmcp serve
Restart=on-failure
RestartSec=3
NoNewPrivileges=false
ProtectSystem=full
ProtectHome=read-only
PrivateTmp=true
ReadWritePaths=/var/lib/hostmcp /tmp /etc/hostmcp

[Install]
WantedBy=multi-user.target
EOF
}

maybe_firewall() {
  if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -qi 'Status: active'; then
    ufw allow "${PORT}/tcp" comment 'hostmcp' >/dev/null 2>&1 || true
  fi
}

print_banner() {
  local ver url mode
  ver="$(local_version)"
  [[ -z "$ver" ]] && ver="0.2.1"
  url="${PUBLIC_URL}"
  mode="${1:-installed}"

  printf '\n'
  printf '%s' "$CYAN"
  cat <<'EOF'
  ██╗  ██╗ ██████╗ ███████╗████████╗███╗   ███╗ ██████╗██████╗ 
  ██║  ██║██╔═══██╗██╔════╝╚══██╔══╝████╗ ████║██╔════╝██╔══██╗
  ███████║██║   ██║███████╗   ██║   ██╔████╔██║██║     ██████╔╝
  ██╔══██║██║   ██║╚════██║   ██║   ██║╚██╔╝██║██║     ██╔═══╝ 
  ██║  ██║╚██████╔╝███████║   ██║   ██║ ╚═╝ ██║╚██████╗██║     
  ╚═╝  ╚═╝ ╚═════╝ ╚══════╝   ╚═╝   ╚═╝     ╚═╝ ╚═════╝╚═╝     
EOF
  printf '%s' "$RESET"
  printf '  %sC L I%s  %sv%s%s\n' "$GREY" "$RESET" "$CYAN" "$ver" "$RESET"
  printf '  %s──────────────────────────────────────────────%s\n' "$DIM" "$RESET"
  printf '\n'
  case "$mode" in
    uptodate)
      printf '  %sAlready up to date%s\n' "$BOLD" "$RESET"
      ;;
    updated)
      printf '  %sUpdated successfully%s\n' "$BOLD" "$RESET"
      ;;
    *)
      printf '  %sOpen the setup UI%s\n' "$BOLD" "$RESET"
      ;;
  esac
  printf '  %s%s%s\n' "$CYAN" "$url" "$RESET"
  printf '\n'
  if [[ "$mode" == "installed" ]]; then
    printf '  %sCreate your admin account in the browser, then connect Claude or Cursor to the MCP URL shown there.%s\n' "$GREY" "$RESET"
    printf '\n'
  fi
  if [[ "${DETECTED_IP:-}" == "SERVER_IP" ]]; then
    printf '  %sCould not detect a public IP. Replace SERVER_IP with this machine'\''s address.%s\n' "$GREY" "$RESET"
    printf '\n'
  fi
  printf '  %sAllow TCP %s if a firewall is enabled.%s\n' "$GREY" "$PORT" "$RESET"
  printf '\n'
}

ensure_running() {
  systemctl daemon-reload
  systemctl enable --now hostmcp
  sleep 1
  systemctl is-active --quiet hostmcp || {
    red "hostmcp service failed to start"
    journalctl -u hostmcp -n 30 --no-pager || true
    exit 1
  }
}

do_update() {
  local tag="$1"
  local from to
  from="$(normalize_ver "$(local_version)")"
  info "Updating hostmcp ${from} → $(normalize_ver "$tag") ..."
  download_binary "$tag"
  write_unit
  # Keep /etc/hostmcp/env (PUBLIC_URL, custom bind)
  write_env
  systemctl daemon-reload
  systemctl restart hostmcp
  sleep 1
  systemctl is-active --quiet hostmcp || {
    red "hostmcp service failed to start after update"
    journalctl -u hostmcp -n 30 --no-pager || true
    exit 1
  }
  to="$(normalize_ver "$(local_version)")"
  green "Updated to v${to}"
  print_banner updated
}

do_install() {
  local tag="$1"
  info "Installing hostmcp $(normalize_ver "$tag") ..."
  install_deps
  download_binary "$tag"
  setup_user
  write_env
  write_unit
  maybe_firewall
  ensure_running
  print_banner installed
}

main() {
  need_root

  local tag target_ver current
  tag="$(resolve_target_tag)"
  target_ver="$(normalize_ver "$tag")"
  current="$(normalize_ver "$(local_version)")"

  if installed && [[ -n "$current" ]]; then
    if [[ "$current" == "$target_ver" ]]; then
      load_public_url
      print_banner uptodate
      exit 0
    fi
    # Ensure curl exists for the download
    command -v curl >/dev/null 2>&1 || install_deps
    do_update "$tag"
    exit 0
  fi

  do_install "$tag"
}

main "$@"
