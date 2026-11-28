#!/usr/bin/env bash
#
# JazPanel Uninstaller
# Removes JazPanel completely from the server.
#
set -euo pipefail

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BOLD='\033[1m'
NC='\033[0m'

if [ "$EUID" -ne 0 ]; then
    echo -e "${RED}Run as root${NC}"
    exit 1
fi

echo ""
echo -e "${YELLOW}${BOLD}JazPanel Uninstaller${NC}"
echo ""
echo "This will remove:"
echo "  - Agent and API binaries and systemd services"
echo "  - PostgreSQL container and data volume"
echo "  - Nginx panel config"
echo "  - Config directory (/etc/jazpanel)"
echo "  - Source directory (/opt/jazpanel, if present)"
echo ""
echo -e "${YELLOW}Database and backup data will be DELETED.${NC}"
echo ""

if [ -t 0 ]; then
    echo -n "Continue? [y/N] "
    read -r REPLY
    if [[ ! "$REPLY" =~ ^[Yy]$ ]]; then
        echo "Aborted."
        exit 0
    fi
fi

echo ""

# Stop and remove agent service
echo -e "${GREEN}[+]${NC} Removing agent service..."
systemctl stop jazpanel-agent 2>/dev/null || true
systemctl disable jazpanel-agent 2>/dev/null || true
rm -f /etc/systemd/system/jazpanel-agent.service
rm -f /usr/local/bin/jazpanel-agent

# Stop and remove API service
echo -e "${GREEN}[+]${NC} Removing API service..."
systemctl stop jazpanel-api 2>/dev/null || true
systemctl disable jazpanel-api 2>/dev/null || true
rm -f /etc/systemd/system/jazpanel-api.service
rm -f /usr/local/bin/jazpanel-api

systemctl daemon-reload 2>/dev/null || true

# Remove PostgreSQL container and volume
if docker ps -a --format '{{.Names}}' 2>/dev/null | grep -c "^jazpanel-postgres$" >/dev/null; then
    echo -e "${GREEN}[+]${NC} Removing PostgreSQL container..."
    docker stop jazpanel-postgres 2>/dev/null || true
    docker rm jazpanel-postgres 2>/dev/null || true
fi

if docker volume ls --format '{{.Name}}' 2>/dev/null | grep -c "^jazpanel-pgdata$" >/dev/null; then
    echo -e "${GREEN}[+]${NC} Removing PostgreSQL data volume..."
    docker volume rm jazpanel-pgdata 2>/dev/null || true
fi

# Also handle old Docker Compose deployments
for DIR in /opt/jazpanel/panel /home/*/jazpanel/panel; do
    if [ -f "$DIR/docker-compose.yml" ]; then
        echo -e "${GREEN}[+]${NC} Stopping old Docker Compose deployment at $DIR..."
        (cd "$DIR" && docker compose down -v 2>/dev/null) || true
        break
    fi
done

# Remove nginx config
echo -e "${GREEN}[+]${NC} Removing nginx config..."
rm -f /etc/nginx/sites-enabled/jazpanel-panel.conf
rm -f /etc/nginx/conf.d/jazpanel-panel.conf
nginx -t > /dev/null 2>&1 && (nginx -s reload 2>/dev/null || systemctl reload nginx 2>/dev/null) || true

# Remove CLI binary
echo -e "${GREEN}[+]${NC} Removing CLI binary..."
rm -f /usr/local/bin/jazpanel

# Remove directories
echo -e "${GREEN}[+]${NC} Removing data directories..."
rm -rf /etc/jazpanel
rm -rf /var/run/jazpanel
rm -rf /var/backups/jazpanel
rm -rf /var/lib/jazpanel
rm -rf /var/www/acme

# Remove tmpfiles.d config
rm -f /etc/tmpfiles.d/jazpanel.conf

# Remove the package-manager drop-ins setup.sh/install-agent.sh wrote. Leaving
# the needrestart override behind would keep excluding a jazpanel-agent that
# no longer exists, and silently weaken needrestart for whatever replaces it.
rm -f /etc/needrestart/conf.d/99-jazpanel.conf
rm -f /etc/apt/apt.conf.d/99-jazpanel-lock-wait.conf

# Remove JazPanel crontab entries
(crontab -l 2>/dev/null | grep -v "jazpanel" | crontab -) 2>/dev/null || true

# Remove source (if installed to /opt/jazpanel by install.sh)
if [ -d /opt/jazpanel ]; then
    echo -e "${GREEN}[+]${NC} Removing source directory..."
    rm -rf /opt/jazpanel
fi

echo ""
echo -e "${GREEN}${BOLD}JazPanel removed.${NC}"
echo -e "Note: Docker, Nginx, and Node.js were NOT uninstalled (they may be used by other services)."
echo ""
