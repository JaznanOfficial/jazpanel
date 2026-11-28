#!/usr/bin/env bash
# HostMCP one-command installer (Debian/Ubuntu)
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

install_deps() {
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq curl ca-certificates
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
  local ver url
  ver="$(/usr/local/bin/hostmcp version 2>/dev/null | awk '{print $2}' || echo '0.2.1')"
  url="${PUBLIC_URL}"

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
  printf '  %sOpen the setup UI%s\n' "$BOLD" "$RESET"
  printf '  %s%s%s\n' "$CYAN" "$url" "$RESET"
  printf '\n'
  printf '  %sCreate your admin account in the browser, then connect Claude or Cursor to the MCP URL shown there.%s\n' "$GREY" "$RESET"
  printf '\n'
  if [[ "$DETECTED_IP" == "SERVER_IP" ]]; then
    printf '  %sCould not detect a public IP. Replace SERVER_IP with this machine'\''s address.%s\n' "$GREY" "$RESET"
    printf '\n'
  fi
  printf '  %sAllow TCP %s if a firewall is enabled.%s\n' "$GREY" "$PORT" "$RESET"
  printf '\n'
}

main() {
  need_root
  install_deps
  download_binary
  setup_user
  write_env
  write_unit
  maybe_firewall
  systemctl daemon-reload
  systemctl enable --now hostmcp
  # Give the service a moment
  sleep 1
  systemctl is-active --quiet hostmcp || {
    red "hostmcp service failed to start"
    journalctl -u hostmcp -n 30 --no-pager || true
    exit 1
  }
  print_banner
}

main "$@"
