#!/usr/bin/env bash
# Installed as devagent-task. Everything the app does with a task, besides git, goes through
# here, so the app never builds a shell command line.
#   auth                                 the Claude login as JSON
#   create <task> <branch> <base>        a git bundle holding <base> on stdin
#   instructions <task>                  text on stdin, kept outside the task folder
#   exclude <task>                       patterns on stdin, never committed
#   agent <task> <claude arguments...>   runs Claude in the task folder, prompt on stdin
#   run <task> checks|setup <command>    runs a project command inside the command sandbox
#   remove <task>
set -euo pipefail
export RUSTUP_HOME=/opt/rust/rustup PATH="$PATH:/opt/rust/cargo/bin"
# npm would otherwise look for a newer version of itself, where there is no network
export NO_UPDATE_NOTIFIER=1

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
if [[ $sub != create && $sub != remove && ! -d $work ]]; then
  echo "devagent-task: no such task: $name" >&2
  exit 66
fi

case $sub in
  create)
    branch=${1:?} base=${2:?}
    rm -rf "$work" "$gitdir" "$runs" "$sessions"
    mkdir -p "$work" "$runs"
    git init -q --separate-git-dir="$gitdir" "$work"
    cat >"$gitdir/incoming.bundle"
    devagent-git "$name" fetch -q "$gitdir/incoming.bundle" "refs/heads/$base"
    devagent-git "$name" checkout -q -b "$branch" FETCH_HEAD
    rm "$gitdir/incoming.bundle"
    ;;
  instructions)
    cat >"$runs/instructions.md"
    ;;
  exclude)
    cat >>"$gitdir/info/exclude"
    ;;
  agent)
    # The pointer file may have been replaced, by a fake repository or a link. Remove, then write.
    rm -rf "$work/.git"
    printf 'gitdir: %s\n' "$gitdir" >"$work/.git"
    cd "$work"
    exec claude "$@"
    ;;
  run)
    profile=${1:?} command=${2:?}
    [[ $profile == checks || $profile == setup ]] || { echo "devagent-task: bad profile" >&2; exit 64; }
    cd "$work"
    exec srt --settings "/etc/devagent/srt-$profile.json" -c "$command" </dev/null 2>&1
    ;;
  remove)
    rm -rf "$work" "$gitdir" "$runs" "$sessions"
    ;;
  *)
    echo "devagent-task: unknown subcommand: $sub" >&2
    exit 64
    ;;
esac
