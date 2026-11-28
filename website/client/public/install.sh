#!/usr/bin/env bash
#
# JazPanel Quick Installer
# Usage: curl -sL https://raw.githubusercontent.com/JaznanOfficial/jazpanel/main/scripts/install.sh | bash
#
# Modes:
#   Default:              Clone repo, download pre-built binaries (fast, no Rust needed)
#   BUILD_FROM_SOURCE=1:  Clone repo, build from source (requires Rust, ~3GB RAM)
#   FORCE_REINSTALL=1:    Always run full setup.sh even if already installed
#
set -euo pipefail

VERSION="${JAZPANEL_VERSION:-main}"
INSTALL_DIR="/opt/jazpanel"

RED='\033[0;31m'
GREEN='\033[0;32m'
BOLD='\033[1m'
NC='\033[0m'

echo ""
echo -e "${GREEN}${BOLD}JazPanel Installer${NC}"
echo -e "  Free, self-hosted server management panel"
echo ""

# Check root
if [ "$EUID" -ne 0 ]; then
    echo -e "${RED}Error: Run as root — sudo bash or pipe to sudo bash${NC}"
    exit 1
fi

# Detect package manager
if command -v apt-get &> /dev/null; then
    PKG_INSTALL="apt-get install -y"
    PKG_UPDATE="apt-get update -y"
elif command -v dnf &> /dev/null; then
    PKG_INSTALL="dnf install -y"
    PKG_UPDATE="dnf check-update || true"
elif command -v yum &> /dev/null; then
    PKG_INSTALL="yum install -y"
    PKG_UPDATE="yum check-update || true"
else
    echo -e "${RED}Error: No supported package manager found (apt/dnf/yum)${NC}"
    exit 1
fi

# Install git if needed
if ! command -v git &> /dev/null; then
    echo -e "${GREEN}[+]${NC} Installing git..."
    $PKG_UPDATE > /dev/null 2>&1
    $PKG_INSTALL git > /dev/null 2>&1
fi

# Clone or update repo
if [ -d "$INSTALL_DIR/.git" ]; then
    echo -e "${GREEN}[+]${NC} Updating existing installation..."
    if ! (cd "$INSTALL_DIR" && git pull --ff-only); then
        echo -e "${RED}[x] Git update failed (local changes?). Run: cd $INSTALL_DIR && git stash && git pull${NC}" >&2
        exit 1
    fi
else
    echo -e "${GREEN}[+]${NC} Downloading JazPanel..."
    rm -rf "$INSTALL_DIR"
    git clone --quiet --depth 1 -b "$VERSION" https://github.com/JaznanOfficial/jazpanel.git "$INSTALL_DIR"
fi

# Default to pre-built binaries unless BUILD_FROM_SOURCE=1
if [ "${BUILD_FROM_SOURCE:-0}" != "1" ]; then
    export INSTALL_FROM_RELEASE=1
fi

# Already installed → update only (not a full setup re-run)
if [ "${FORCE_REINSTALL:-0}" != "1" ] \
    && [ -x /usr/local/bin/jazpanel-api ] \
    && [ -f /etc/jazpanel/api.env ] \
    && [ -f /etc/systemd/system/jazpanel-api.service ]; then
    echo -e "${GREEN}[+]${NC} Existing install detected — running update (not full setup)"
    echo -e "    Tip: FORCE_REINSTALL=1 to force a full setup.sh re-run"
    exec bash "$INSTALL_DIR/scripts/update.sh"
fi

# First-time install
echo -e "${GREEN}[+]${NC} Running setup..."
exec bash "$INSTALL_DIR/scripts/setup.sh"
