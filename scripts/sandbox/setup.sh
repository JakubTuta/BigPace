#!/usr/bin/env bash
# Configures the "bigpace" WSL2 distribution. Run by provision.sh, as root, inside it.
# Safe to run again. Versions and checksums are pinned: change them deliberately.
set -euo pipefail

NODE_VERSION=v26.15.1
NODE_SHA256=382e7f8a496c242fcfa2063d23d7904cb5b0629a6cb059e26548f047511e41ae
CLAUDE_VERSION=2.1.355
CLAUDE_SHA256=74c5538dddbdbacc701f55ada9b49f5b28790929678fcefe7e2e0c0331e48eb2
SRT_VERSION=0.0.84
RUSTUP_VERSION=1.29.4
RUSTUP_SHA256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
RUST_VERSION=1.100.1
# Chrome's headless shell, for `screenshot` (Chrome for Testing)
BROWSER_VERSION=159.0.8154.112
BROWSER_SHA256=698e182d4e1144476a76e1453057a7cd8b4a5532270ff8813942df620b02a802
# drives that browser, for `browse`
PLAYWRIGHT_VERSION=1.66.1
PLAYWRIGHT_SHA256=278b23535e0c0047aba3e773dc6733320afcc029d045664ee56b6e0d272ec743
AGENT=agent

here=$(cd "$(dirname "$0")" && pwd)
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 1; }
[ "${WSL_DISTRO_NAME:-}" = bigpace ] || { echo "refusing: this is not the bigpace distribution" >&2; exit 1; }

step() { printf '\n== %s\n' "$*"; }
fetch() { # url sha256 destination
  curl -fsSL --proto '=https' -o "$3" "$1"
  echo "$2  $3" | sha256sum -c --quiet -
}
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT; chmod 755 "$tmp"

step "system packages"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get upgrade -y -qq >/dev/null
apt-get install -y -qq --no-install-recommends \
  bubblewrap socat ripgrep git curl ca-certificates xz-utils build-essential \
  python3 python3-venv python3-pip \
  libnss3 libnspr4 libasound2t64 fonts-liberation fonts-noto-color-emoji >/dev/null

step "Node $NODE_VERSION"
if [ "$(node --version 2>/dev/null || true)" != "$NODE_VERSION" ]; then
  fetch "https://nodejs.org/dist/$NODE_VERSION/node-$NODE_VERSION-linux-x64.tar.xz" "$NODE_SHA256" "$tmp/node.tar.xz"
  tar -xJf "$tmp/node.tar.xz" -C /usr/local --strip-components=1 --no-same-owner
fi

step "sandbox-runtime $SRT_VERSION"
npm install -g --ignore-scripts --no-fund --no-audit "@anthropic-ai/sandbox-runtime@$SRT_VERSION" >/dev/null

step "Claude Code $CLAUDE_VERSION"
# root-owned, so agent code can't replace it
if ! /usr/local/bin/claude --version 2>/dev/null | grep -q "^$CLAUDE_VERSION "; then
  fetch "https://downloads.claude.ai/claude-code-releases/$CLAUDE_VERSION/linux-x64/claude" "$CLAUDE_SHA256" "$tmp/claude"
  install -o root -g root -m 755 "$tmp/claude" /usr/local/bin/claude
fi

step "Rust $RUST_VERSION"
export RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=/opt/rust/cargo
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
  fetch "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/x86_64-unknown-linux-gnu/rustup-init" "$RUSTUP_SHA256" "$tmp/rustup-init"
  chmod 755 "$tmp/rustup-init"
  "$tmp/rustup-init" -y -q --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" -c clippy -c rustfmt
fi
"$CARGO_HOME/bin/rustup" default "$RUST_VERSION" >/dev/null
cat > /etc/profile.d/bigpace.sh <<'PROFILE'
export RUSTUP_HOME=/opt/rust/rustup
export PATH="$PATH:/opt/rust/cargo/bin"
PROFILE
unset RUSTUP_HOME CARGO_HOME

step "headless browser $BROWSER_VERSION"
# root-owned, so agent code can't change it
if [ "$(cat /opt/bigpace-browser/version 2>/dev/null || true)" != "$BROWSER_VERSION" ]; then
  fetch "https://storage.googleapis.com/chrome-for-testing-public/$BROWSER_VERSION/linux64/chrome-headless-shell-linux64.zip" "$BROWSER_SHA256" "$tmp/browser.zip"
  python3 -m zipfile -e "$tmp/browser.zip" "$tmp/browser"
  rm -rf /opt/bigpace-browser
  mv "$tmp/browser/chrome-headless-shell-linux64" /opt/bigpace-browser
  find /opt/bigpace-browser -maxdepth 1 -type f -name 'chrome*' -exec chmod 755 {} +
  echo "$BROWSER_VERSION" > /opt/bigpace-browser/version
  chown -R root:root /opt/bigpace-browser
  chmod -R a+rX,go-w /opt/bigpace-browser
fi

step "Playwright $PLAYWRIGHT_VERSION"
# its core library alone, which needs no other package
if [ "$(cat /opt/bigpace-playwright/bigpace-version 2>/dev/null || true)" != "$PLAYWRIGHT_VERSION" ]; then
  fetch "https://registry.npmjs.org/playwright-core/-/playwright-core-$PLAYWRIGHT_VERSION.tgz" "$PLAYWRIGHT_SHA256" "$tmp/playwright.tgz"
  mkdir "$tmp/playwright"
  tar -xzf "$tmp/playwright.tgz" -C "$tmp/playwright" --strip-components=1 --no-same-owner
  rm -rf /opt/bigpace-playwright
  mv "$tmp/playwright" /opt/bigpace-playwright
  echo "$PLAYWRIGHT_VERSION" > /opt/bigpace-playwright/bigpace-version
  chown -R root:root /opt/bigpace-playwright
  chmod -R a+rX,go-w /opt/bigpace-playwright
fi

step "agent user"
id "$AGENT" >/dev/null 2>&1 || useradd --create-home --shell /bin/bash "$AGENT"
passwd --lock "$AGENT" >/dev/null
for group in sudo adm; do gpasswd --delete "$AGENT" "$group" >/dev/null 2>&1 || true; done
# work/<task> holds the files an agent sees, git/<task> its git folder, runs/<task> what the app
# gives an agent and the agent must not change
for dir in work git runs caches; do install -d -o "$AGENT" -g "$AGENT" -m 700 "/home/$AGENT/$dir"; done
# package caches must exist, or the sandbox cannot grant write access to them; bigpace-task
# mounts each task's own over them
for dir in .npm .cache .cargo; do install -d -o "$AGENT" -g "$AGENT" -m 700 "/home/$AGENT/$dir"; done
# holds the API key, if one is saved; it must exist for the sandbox to hide it
for dir in .config .config/bigpace; do install -d -o "$AGENT" -g "$AGENT" -m 700 "/home/$AGENT/$dir"; done

step "tool folders"
# Toolchains projects ask for are downloaded here, by the tools step only: the sandboxes around
# project code and agents can read these folders but not write them.
install -d -o "$AGENT" -g "$AGENT" -m 755 /opt/bigpace-tools
chown -R "$AGENT:$AGENT" /opt/rust/rustup

step "configuration"
install -D -o root -g root -m 644 "$here/managed-settings.json" /etc/claude-code/managed-settings.json
# For trusted projects: the same, without the rule that refuses every site not listed, so that
# auto mode can let a command reach the sites it names. Made from the first, so they can't drift.
install -d -o root -g root -m 755 /etc/bigpace
python3 - /etc/claude-code/managed-settings.json /etc/bigpace/managed-settings-open.json <<'OPEN'
import json, sys
settings = json.load(open(sys.argv[1]))
del settings["sandbox"]["network"]
json.dump(settings, open(sys.argv[2], "w"), indent=2)
OPEN
chmod 644 /etc/bigpace/managed-settings-open.json
install -D -o root -g root -m 644 "$here/srt-checks.json" /etc/bigpace/srt-checks.json
install -D -o root -g root -m 644 "$here/srt-setup.json" /etc/bigpace/srt-setup.json
install -D -o root -g root -m 644 "$here/srt-tools.json" /etc/bigpace/srt-tools.json
install -o root -g root -m 755 "$here/tools.sh" /usr/local/bin/bigpace-tools
install -o root -g root -m 755 "$here/screenshot.sh" /usr/local/bin/screenshot
install -o root -g root -m 755 "$here/browse.js" /usr/local/bin/browse
install -o root -g root -m 755 "$here/task-git.sh" /usr/local/bin/bigpace-git
install -o root -g root -m 755 "$here/task.sh" /usr/local/bin/bigpace-task
install -o root -g root -m 644 "$here/wsl.conf" /etc/wsl.conf
# stop the first-run wizard, which would create a second user with sudo rights
sed -i '/^command *= *\/usr\/lib\/wsl\/wsl-setup/d' /etc/wsl-distribution.conf

# folders left from a first boot that happened before wsl.conf applied
for dir in /mnt/[a-z]; do if [ -d "$dir" ] && ! mountpoint -q "$dir"; then rmdir "$dir" 2>/dev/null || true; fi; done

step "done"
echo "restart the distribution to apply wsl.conf: wsl --terminate bigpace"
