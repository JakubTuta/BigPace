#!/usr/bin/env bash
# Installed as devagent-git. The only way the app runs git on a task:
#   devagent-git <task> <git arguments...>
# Files in a task folder can make git run programs, so git gets a small sandbox of its own:
# no network, and nothing from /home except the task folder and its git folder.
set -euo pipefail

name=${1:?usage: devagent-git <task> <git arguments...>}
shift
[[ $name =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || { echo "devagent-git: bad task name" >&2; exit 64; }
work=$HOME/work/$name gitdir=$HOME/git/$name
[[ -d $work && -d $gitdir ]] || { echo "devagent-git: no such task: $name" >&2; exit 66; }

# Git looks inside nested repositories and obeys their settings. A task has no reason to hold one.
# (Submodules are therefore not supported.)
nested=$(find "$work" -mindepth 2 -name .git -print -quit)
[[ -z $nested ]] || { echo "devagent-git: refusing, nested repository: $nested" >&2; exit 65; }

exec bwrap --die-with-parent --new-session --unshare-all \
  --ro-bind /usr /usr --ro-bind /etc /etc \
  --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
  --proc /proc --dev /dev --tmpfs /tmp --tmpfs /home \
  --bind "$work" "$work" --bind "$gitdir" "$gitdir" \
  --clearenv --setenv PATH /usr/bin:/bin --setenv HOME /tmp --setenv LANG C.UTF-8 \
  --chdir "$work" \
  git --git-dir="$gitdir" --work-tree="$work" -c core.hooksPath=/dev/null -c core.fsmonitor=false "$@"
