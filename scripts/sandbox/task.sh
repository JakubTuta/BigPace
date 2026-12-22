#!/usr/bin/env bash
# Installed as devagent-task. Everything the app does with a task, besides git, goes through
# here, so the app never builds a shell command line.
#   auth                                 the Claude login as JSON
#   create <task> <branch> <ref>         a git bundle holding <ref> on stdin
#   instructions <task>                  text on stdin, kept outside the task folder
#   exclude <task>                       patterns on stdin, never committed
#   agent <task> <claude arguments...>   runs Claude in the task folder, prompt on stdin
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

sub=${1:?usage: devagent-task <subcommand> ...}
shift
if [[ $sub == auth ]]; then
  cd
  exec claude auth status
fi

name=${1:?missing task name}
shift
[[ $name =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || { echo "devagent-task: bad task name" >&2; exit 64; }
work=$HOME/work/$name gitdir=$HOME/git/$name runs=$HOME/runs/$name
# where Claude keeps this task's conversations, which hold the project's code
sessions=$HOME/.claude/projects/-home-agent-work-$name
own=$HOME/caches/$name
if [[ $sub != create && $sub != remove && ! -d $work ]]; then
  echo "devagent-task: no such task: $name" >&2
  exit 66
fi

# folders of the toolchains this task's project asked for
extra=
[[ -s $runs/path ]] && extra=$(paste -sd: "$runs/path")

# Runs a program that sees the task's folders in place of the shared ones. Mounting them over the
# usual paths holds for every tool and sandbox profile, whatever it reads from its environment.
in_own_folders() {
  mkdir -p "$own"/{tmp,npm,cache,cargo}
  exec bwrap --die-with-parent --dev-bind / / \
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
    devagent-git "$name" fetch -q "$gitdir/incoming.bundle" "$start"
    devagent-git "$name" checkout -q -b "$branch" FETCH_HEAD
    rm "$gitdir/incoming.bundle"
    ;;
  instructions)
    cat >"$runs/instructions.md"
    ;;
  exclude)
    cat >>"$gitdir/info/exclude"
    ;;
  tools)
    for tool in "$@"; do
      [[ $tool =~ ^[a-z]+(@[A-Za-z0-9._/,:-]+)?$ ]] || { echo "devagent-task: bad tool" >&2; exit 64; }
    done
    # nothing of the task is opened to this step
    cd /tmp
    if ! out=$("${srt[@]}" --settings /etc/devagent/srt-tools.json -c "devagent-tools $*" \
      </dev/null 2>"$runs/tools.log"); then
      cat "$runs/tools.log"
      exit 1
    fi
    grep '^/opt/devagent-tools/' <<<"$out" >"$runs/path" || true
    ;;
  agent)
    # The pointer file may have been replaced, by a fake repository or a link. Remove, then write.
    rm -rf "$work/.git"
    printf 'gitdir: %s\n' "$gitdir" >"$work/.git"
    cd "$work"
    [[ -n $extra ]] && export PATH="$extra:$PATH"
    in_own_folders /usr/local/bin/claude "$@"
    ;;
  run)
    profile=${1:?} command=${2:?}
    [[ $profile == checks || $profile == setup ]] || { echo "devagent-task: bad profile" >&2; exit 64; }
    cd "$work"
    # srt points TMPDIR at a folder it doesn't make, and some tools insist that it exists
    # all network goes through srt's proxy, and Yarn only looks for it under its own names
    [[ $profile == setup ]] &&
      command="export YARN_HTTP_PROXY=\"\$HTTP_PROXY\" YARN_HTTPS_PROXY=\"\$HTTPS_PROXY\"; $command"
    command="mkdir -p \"\${TMPDIR:-/tmp}\"; $command"
    [[ -n $extra ]] && command="export PATH='$extra':\"\$PATH\"; $command"
    in_own_folders "${srt[@]}" --settings "/etc/devagent/srt-$profile.json" -c "$command" </dev/null 2>&1
    ;;
  remove)
    delete "$work" "$gitdir" "$runs" "$sessions" "$own"
    ;;
  *)
    echo "devagent-task: unknown subcommand: $sub" >&2
    exit 64
    ;;
esac
