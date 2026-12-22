#!/usr/bin/env bash
# Installed as devagent-tools. Downloads the toolchains projects ask for, into folders that agents
# and project code can read but not write, so one task can't change another's compiler. It runs
# no project code: the app reads the version files and asks for exact tools here, and
# devagent-task runs this inside the tools sandbox.
#   devagent-tools <tool>[@<version>]...    prints the folders to put on PATH
set -euo pipefail

UV_VERSION=0.14.0
POETRY_VERSION=2.5.3
TOOLS=/opt/devagent-tools

bad() { echo "devagent-tools: cannot get $1" >&2; exit 64; }

scratch=$(mktemp -d /tmp/devagent-tools.XXXXXX)
trap 'rm -rf "$scratch"' EXIT
# Its own caches: the shared ones can be written by project code.
export HOME=$scratch TMPDIR=$scratch npm_config_cache=$scratch/npm PIP_CACHE_DIR=$scratch/pip
export UV_CACHE_DIR=$scratch/uv UV_PYTHON_INSTALL_DIR=$TOOLS/python
# this step is where Python is downloaded; project commands are told never to
export UV_PYTHON_DOWNLOADS=manual
cd "$scratch"
# two tasks may want the same tool at once
exec 9>"$TOOLS/.lock"
flock 9

# A folder is a tool only once .ready is in it, so a half download is never used.
ready() { [[ -f $1/.ready ]]; }
fresh() { rm -rf "$1" && mkdir -p "$1"; }

# $1 is a python package, installed alone in a folder whose "only" holds just its command
from_pypi() {
  local name=$1 version=$2 dir=$TOOLS/$1-$2
  if ! ready "$dir"; then
    fresh "$dir"
    python3 -m venv "$dir/venv" >&2
    "$dir/venv/bin/pip" install -q "$name==$version" >&2
    mkdir "$dir/only"
    ln -s "../venv/bin/$name" "$dir/only/$name"
    touch "$dir/.ready"
  fi
  echo "$dir/only"
}

node() {
  local full dir file
  [[ $1 =~ ^([0-9]+(\.[0-9]+){0,2}|lts(/[a-z]+)?)$ ]] || bad "node@$1"
  full=$(curl -fsSL --proto '=https' https://nodejs.org/dist/index.json | python3 -c '
import json, sys
wanted = sys.argv[1]
for release in json.load(sys.stdin):  # newest first
    version = release["version"][1:]
    if wanted == "lts":
        found = bool(release["lts"])
    elif wanted.startswith("lts/"):
        found = str(release["lts"]).lower() == wanted[4:]
    else:
        found = (version + ".").startswith(wanted + ".")
    if found:
        print(version)
        break
' "$1")
  [[ -n $full ]] || bad "node@$1: there is no such version"
  dir=$TOOLS/node-$full
  if ! ready "$dir"; then
    fresh "$dir"
    file=node-v$full-linux-x64.tar.xz
    curl -fsSL --proto '=https' -o "$file" "https://nodejs.org/dist/v$full/$file"
    curl -fsSL --proto '=https' "https://nodejs.org/dist/v$full/SHASUMS256.txt" |
      grep " $file\$" | sha256sum -c --quiet - >&2
    tar -xJf "$file" -C "$dir" --strip-components=1 --no-same-owner
    touch "$dir/.ready"
  fi
  echo "$dir/bin"
}

# pnpm and yarn, from the npm registry, which checks what it serves
from_npm() {
  local name=$1 version=$2 package=$1 dir
  [[ $version =~ ^[0-9]+(\.[0-9]+){0,2}$ ]] || bad "$name@$version"
  # yarn 2 and later is published under another name
  [[ $name == yarn && ${version%%.*} != 1 ]] && package=@yarnpkg/cli-dist
  dir=$TOOLS/$name-$version
  if ! ready "$dir"; then
    fresh "$dir"
    npm install --prefix "$dir" --ignore-scripts --no-audit --no-fund --no-package-lock \
      "$package@$version" >&2
    touch "$dir/.ready"
  fi
  echo "$dir/node_modules/.bin"
}

python() {
  local found
  [[ $1 =~ ^3\.[0-9]+(\.[0-9]+)?$ ]] || bad "python@$1"
  local uv
  uv=$(from_pypi uv "$UV_VERSION")/uv
  "$uv" python install --no-bin "$1" >&2
  found=$(UV_PYTHON_PREFERENCE=only-managed "$uv" python find --no-project "$1")
  dirname "$found"
}

rust() {
  local parts channel part options=()
  IFS=, read -ra parts <<<"$1"
  channel=${parts[0]}
  [[ $channel =~ ^(stable|beta|nightly|1\.[0-9]+(\.[0-9]+)?)(-[0-9]{4}-[0-9]{2}-[0-9]{2})?$ ]] ||
    bad "rust@$channel"
  for part in "${parts[@]:1}"; do
    case $part in
      target:[a-z0-9]*) options+=(--target "${part#target:}") ;;
      [a-z]*) options+=(--component "$part") ;;
      *) bad "rust@$1" ;;
    esac
  done
  # rustup picks the toolchain from the project's own file, so nothing goes on PATH
  RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=$scratch/cargo /opt/rust/cargo/bin/rustup \
    toolchain install "$channel" --profile minimal --no-self-update "${options[@]}" >&2
}

for spec in "$@"; do
  name=${spec%%@*} version=${spec#*@}
  case $name in
    node)
      dir=$(node "$version")
      echo "$dir"
      # the package managers are installed with the project's node
      export PATH="$dir:$PATH"
      ;;
    pnpm | yarn) from_npm "$name" "$version" ;;
    python) python "$version" ;;
    uv) from_pypi uv "$UV_VERSION" ;;
    poetry) from_pypi poetry "$POETRY_VERSION" ;;
    rust) rust "$version" ;;
    *) bad "$spec" ;;
  esac
done
