#!/usr/bin/env bash
# Installed as bigpace-task. Everything the app does with a task, besides git, goes through
# here, so the app never builds a shell command line.
#   auth                                 the Claude login as JSON
#   api-auth                             the same, with the saved API key
#   key status|set|remove                the API key that pays with pre-paid credits; set takes
#                                        it on stdin
#   usage                                the plan's limits, asked for on stdin
#   create <task> <branch> <ref>         a git bundle holding <ref> on stdin
#   receive <task> <refspec>...          a git bundle on stdin, fetched into refs/bigpace/
#   instructions <task>                  text on stdin, kept outside the task folder
#   exclude <task>                       patterns on stdin, never committed
#   put <task> <path>                    a file for the task folder on stdin
#   picture <task> <name>                a picture an agent took, on stdout
#   agent <task> <claude arguments...>   runs Claude in the task folder, prompt on stdin
#   api-agent <task> <arguments...>      the same, paid with API credits
# Either takes --open-network first, for a trusted project: its commands may reach the sites
# they name, each checked by auto mode.
#   tools <task> <tool>...               gets the toolchains the project asks for
#   run <task> checks|setup <command>    runs a project command inside the command sandbox
#   remove <task>
# Project code and agents get package caches and a /tmp of the task's own, so that what one task
# leaves there can't reach another.
set -euo pipefail
export RUSTUP_HOME=/opt/rust/rustup PATH="$PATH:/opt/rust/cargo/bin"
# npm would otherwise look for a newer version of itself, where there is no network
export NO_UPDATE_NOTIFIER=1
# keep what a package manager installs where the checks can read it: in the task folder
export YARN_ENABLE_GLOBAL_CACHE=false YARN_ENABLE_TELEMETRY=0 YARN_ENABLE_IMMUTABLE_INSTALLS=false
export UV_PYTHON_DOWNLOADS=never UV_LINK_MODE=copy POETRY_VIRTUALENVS_IN_PROJECT=true
export npm_config_store_dir=$HOME/.cache/pnpm-store npm_config_verify_deps_before_run=false
# by path: a project's own node must not be what runs the sandbox
srt=(/usr/local/bin/node /usr/local/lib/node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js)

sub=${1:?usage: bigpace-task <subcommand> ...}
shift
# The API key stays in here, where no command an agent or a project runs can read it.
key=$HOME/.config/bigpace/api-key
if [[ $sub == key ]]; then
  case ${1:-} in
    status)
      [[ -s $key ]] || exit 10
      ;;
    set)
      read -r value || true
      # an Admin key or a sign-in token must not end up here
      [[ $value =~ ^sk-ant-api[A-Za-z0-9_-]+$ ]] || { echo "bigpace-task: that is not an API key" >&2; exit 65; }
      # A free question to Anthropic, so a key that doesn't work is refused now rather than by a
      # task. The key goes on stdin: a command line can be read by others.
      code=$(printf 'x-api-key: %s\nanthropic-version: 2023-06-01\n' "$value" |
        curl -s -o /dev/null -w '%{http_code}' --max-time 20 -H @- https://api.anthropic.com/v1/models) || true
      [[ $code != 401 && $code != 403 ]] || { echo "bigpace-task: Anthropic refused this key" >&2; exit 65; }
      (umask 077; mkdir -p "${key%/*}"; printf '%s\n' "$value" >"$key")
      [[ $code == 200 ]] && echo checked || echo unchecked
      ;;
    remove)
      rm -f "$key"
      ;;
    *)
      echo "bigpace-task: unknown key subcommand" >&2
      exit 64
      ;;
  esac
  exit 0
fi
# Only these two see the key. Without it Claude uses the claude.ai login.
if [[ $sub == api-auth || $sub == api-agent ]]; then
  [[ -s $key ]] || { echo "bigpace-task: no API key is saved" >&2; exit 10; }
  ANTHROPIC_API_KEY=$(<"$key")
  export ANTHROPIC_API_KEY
fi
if [[ $sub == auth || $sub == api-auth ]]; then
  cd
  exec claude auth status
fi
if [[ $sub == usage ]]; then
  cd
  # Claude answers this from its sign-in, without calling a model. It gets no tools.
  exec claude -p --input-format stream-json --output-format stream-json --verbose \
    --safe-mode --strict-mcp-config --restricted --no-session-persistence --tools ''
fi

name=${1:?missing task name}
shift
[[ $name =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || { echo "bigpace-task: bad task name" >&2; exit 64; }
work=$HOME/work/$name gitdir=$HOME/git/$name runs=$HOME/runs/$name
# where Claude keeps this task's conversations, which hold the project's code
sessions=$HOME/.claude/projects/-home-agent-work-$name
own=$HOME/caches/$name
if [[ $sub != create && $sub != remove && ! -d $work ]]; then
  echo "bigpace-task: no such task: $name" >&2
  exit 66
fi

# folders of the toolchains this task's project asked for
extra=
[[ -s $runs/path ]] && extra=$(paste -sd: "$runs/path")

# Runs a program that sees the task's folders in place of the shared ones. Mounting them over the
# usual paths holds for every tool and sandbox profile, whatever it reads from its environment.
# mounted over the usual files, for what is allowed to some runs only
over=()

in_own_folders() {
  mkdir -p "$own"/{tmp,npm,cache,cargo}
  exec bwrap --die-with-parent --dev-bind / / "${over[@]}" \
    --bind "$own/tmp" /tmp \
    --bind "$own/npm" "$HOME/.npm" \
    --bind "$own/cache" "$HOME/.cache" \
    --bind "$own/cargo" "$HOME/.cargo" \
    -- "$@"
}

# some tools make their cached folders read-only, which stops rm from emptying them
delete() {
  chmod -R u+rwX "$@" 2>/dev/null || true
  rm -rf "$@"
}

case $sub in
  create)
    branch=${1:?} start=${2:?}
    delete "$work" "$gitdir" "$runs" "$sessions" "$own"
    mkdir -p "$work" "$runs"
    git init -q --separate-git-dir="$gitdir" "$work"
    cat >"$gitdir/incoming.bundle"
    bigpace-git "$name" fetch -q "$gitdir/incoming.bundle" "$start"
    bigpace-git "$name" checkout -q -b "$branch" FETCH_HEAD
    rm "$gitdir/incoming.bundle"
    ;;
  receive)
    # only refs of the app's own may be written to
    for spec in "$@"; do
      [[ $spec =~ ^\+refs/[^:[:space:]]+:refs/bigpace/[a-z]+$ ]] ||
        { echo "bigpace-task: bad ref" >&2; exit 64; }
    done
    cat >"$gitdir/incoming.bundle"
    bigpace-git "$name" fetch -q --no-tags "$gitdir/incoming.bundle" "$@"
    rm "$gitdir/incoming.bundle"
    ;;
  instructions)
    cat >"$runs/instructions.md"
    ;;
  exclude)
    cat >>"$gitdir/info/exclude"
    ;;
  put)
    path=${1:?}
    [[ $path != /* && /$path/ != */../* ]] || { echo "bigpace-task: bad path" >&2; exit 64; }
    # Written inside a sandbox that holds only the task folder, so that a link planted there
    # can't send the file anywhere else.
    exec bwrap --die-with-parent --new-session --unshare-all \
      --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
      --dev /dev --tmpfs /tmp --bind "$work" "$work" --chdir "$work" \
      /bin/sh -c 'mkdir -p -- "$(dirname -- "$1")" && rm -rf -- "$1" && cat >"$1"' sh "$path"
    ;;
  picture)
    picture=${1:?}
    [[ $picture =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || { echo "bigpace-task: bad name" >&2; exit 64; }
    # Read inside a sandbox that holds only the task folder, so that a link planted there can't
    # hand over another file. Never more than one byte past what the app takes.
    exec bwrap --die-with-parent --new-session --unshare-all \
      --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
      --dev /dev --ro-bind "$work" "$work" \
      /bin/sh -c '[ -f "$1" ] || exit 66; head -c 5000001 -- "$1"' sh \
      "$work/.bigpace-screenshots/$picture.png"
    ;;
  tools)
    for tool in "$@"; do
      [[ $tool =~ ^[a-z]+(@[A-Za-z0-9._/,:-]+)?$ ]] || { echo "bigpace-task: bad tool" >&2; exit 64; }
    done
    # nothing of the task is opened to this step
    cd /tmp
    if ! out=$("${srt[@]}" --settings /etc/bigpace/srt-tools.json -c "bigpace-tools $*" \
      </dev/null 2>"$runs/tools.log"); then
      cat "$runs/tools.log"
      exit 1
    fi
    grep '^/opt/bigpace-tools/' <<<"$out" >"$runs/path" || true
    ;;
  agent | api-agent)
    if [[ ${1:-} == --open-network ]]; then
      shift
      over=(--ro-bind /etc/bigpace/managed-settings-open.json /etc/claude-code/managed-settings.json)
    fi
    # The pointer file may have been replaced, by a fake repository or a link. Remove, then write.
    rm -rf "$work/.git"
    printf 'gitdir: %s\n' "$gitdir" >"$work/.git"
    cd "$work"
    [[ -n $extra ]] && export PATH="$extra:$PATH"
    in_own_folders /usr/local/bin/claude "$@"
    ;;
  run)
    profile=${1:?} command=${2:?}
    [[ $profile == checks || $profile == setup ]] || { echo "bigpace-task: bad profile" >&2; exit 64; }
    cd "$work"
    # srt points TMPDIR at a folder it doesn't make, and some tools insist that it exists
    # all network goes through srt's proxy, and Yarn only looks for it under its own names
    [[ $profile == setup ]] &&
      command="export YARN_HTTP_PROXY=\"\$HTTP_PROXY\" YARN_HTTPS_PROXY=\"\$HTTPS_PROXY\"; $command"
    command="mkdir -p \"\${TMPDIR:-/tmp}\"; $command"
    [[ -n $extra ]] && command="export PATH='$extra':\"\$PATH\"; $command"
    in_own_folders "${srt[@]}" --settings "/etc/bigpace/srt-$profile.json" -c "$command" </dev/null 2>&1
    ;;
  remove)
    delete "$work" "$gitdir" "$runs" "$sessions" "$own"
    ;;
  *)
    echo "bigpace-task: unknown subcommand: $sub" >&2
    exit 64
    ;;
esac
