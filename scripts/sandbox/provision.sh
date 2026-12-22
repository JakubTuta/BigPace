#!/usr/bin/env bash
# Creates and configures the devagent sandbox. Run from Git Bash on Windows.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"

if ! wsl.exe --list --quiet | tr -d '\0\r' | grep -qx devagent; then
  wsl.exe --install Ubuntu-24.04 --name devagent --no-launch --web-download
fi
# Windows drives aren't mounted inside, so the files are streamed in
tar -c setup.sh wsl.conf managed-settings.json srt-checks.json srt-setup.json srt-tools.json task-git.sh task.sh tools.sh |
  wsl.exe -d devagent -u root --exec bash -c 'rm -rf /root/provision && mkdir -p /root/provision && tar -x -C /root/provision && bash /root/provision/setup.sh'
wsl.exe --terminate devagent
echo "Ready. Sign Claude Code in once with:  wsl -d devagent   then:  claude auth login"
