#!/usr/bin/env bash
# 在一台 Ubuntu 服务器上装好，或者更新。可以重复运行，数据不会动。
#   sudo bash ubuntu.sh agent.tgz [域名]
# agent.tgz 里是 server/ 和 shared/ 两个文件夹。不写域名就只在服务器自己里面听，用 SSH 隧道连。
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo '要用 sudo 运行'; exit 1; }
pack=$(realpath "$1"); domain=${2:-}
[[ -z $domain || $domain =~ ^[A-Za-z0-9.-]+$ ]] || { echo '域名不对'; exit 1; }
export DEBIAN_FRONTEND=noninteractive

# 内存小的机器，开着浏览器会不够用
if ! swapon --show | grep -q .; then
  fallocate -l 4G /swapfile && chmod 600 /swapfile && mkswap /swapfile >/dev/null && swapon /swapfile
  grep -q '^/swapfile' /etc/fstab || echo '/swapfile none swap sw 0 0' >> /etc/fstab
  echo 'vm.swappiness=20' > /etc/sysctl.d/90-agent.conf && sysctl -q --system
fi

apt-get update -q
apt-get install -yq curl ca-certificates gnupg fonts-noto-cjk fonts-noto-core fonts-noto-color-emoji
if ! node -v 2>/dev/null | grep -qE '^v(2[4-9]|[3-9][0-9])'; then
  curl -fsSL https://deb.nodesource.com/setup_24.x -o /tmp/node-setup.sh && bash /tmp/node-setup.sh && apt-get install -yq nodejs
fi
if ! command -v google-chrome-stable >/dev/null; then
  curl -fsSL https://dl.google.com/linux/direct/google-chrome-stable_current_amd64.deb -o /tmp/chrome.deb && apt-get install -yq /tmp/chrome.deb && rm /tmp/chrome.deb
fi

# 不用管理员身份运行：Chrome 的沙盒要这样，出了事也碰不到别的
id agent >/dev/null 2>&1 || useradd --system --create-home --home-dir /var/lib/agent --shell /usr/sbin/nologin agent
install -d -o agent -g agent -m 700 /var/lib/agent /var/lib/agent/data
rm -rf /opt/agent.new && mkdir -p /opt/agent.new
tar -xzf "$pack" -C /opt/agent.new --no-same-owner
(cd /opt/agent.new/server && npm ci --omit=dev --no-audit --no-fund)
if [ ! -f /etc/agent.env ]; then
  install -m 600 /dev/null /etc/agent.env
  printf 'HOST=127.0.0.1\nPORT=8787\nAGENT_DATA=/var/lib/agent/data\n' > /etc/agent.env
fi
if [ -n "$domain" ]; then
  sed -i '/^PUBLIC_URL=/d' /etc/agent.env && echo "PUBLIC_URL=https://$domain" >> /etc/agent.env
fi

cat > /etc/systemd/system/agent.service <<'UNIT'
[Unit]
Description=Personal agent
After=network-online.target
Wants=network-online.target

[Service]
User=agent
WorkingDirectory=/opt/agent/server
EnvironmentFile=/etc/agent.env
ExecStart=/usr/bin/node src/main.ts
Restart=always
RestartSec=3
KillSignal=SIGTERM
TimeoutStopSec=10
PrivateTmp=true
ProtectSystem=full
ProtectHome=true

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl stop agent 2>/dev/null || true
rm -rf /opt/agent.old
[ -d /opt/agent ] && mv /opt/agent /opt/agent.old
mv /opt/agent.new /opt/agent
systemctl enable -q agent && systemctl start agent

if [ -n "$domain" ]; then
  command -v caddy >/dev/null || apt-get install -yq caddy
  printf '%s {\n  reverse_proxy 127.0.0.1:8787\n}\n' "$domain" > /etc/caddy/Caddyfile
  systemctl enable -q caddy && systemctl restart caddy
fi

for _ in $(seq 30); do
  curl -fs http://127.0.0.1:8787/v1/health && { echo; echo '装好了，在运行。'; exit 0; }
  sleep 1
done
journalctl -u agent -n 40 --no-pager
exit 1
