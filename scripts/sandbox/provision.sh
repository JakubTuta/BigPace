#!/usr/bin/env bash
# Creates and configures the bigpace sandbox. Run from Git Bash on Windows.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"

if ! wsl.exe --list --quiet | tr -d '\0\r' | grep -qx bigpace; then
  wsl.exe --install Ubuntu-24.04 --name bigpace --no-launch --web-download
fi
# Windows drives aren't mounted inside, so the files are streamed in
tar -c setup.sh wsl.conf managed-settings.json srt-checks.json srt-setup.json srt-tools.json task-git.sh task.sh tools.sh screenshot.sh browse.js |
  wsl.exe -d bigpace -u root --exec bash -c 'rm -rf /root/provision && mkdir -p /root/provision && tar -x -C /root/provision && bash /root/provision/setup.sh'
wsl.exe --terminate bigpace
echo "Ready. Sign Claude Code in once with:  wsl -d bigpace   then:  claude auth login"
