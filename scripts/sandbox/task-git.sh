#!/usr/bin/env bash
# Installed as bigpace-git. The only way the app runs git on a task:
#   bigpace-git <task> <git arguments...>
# Files in a task folder can make git run programs, so git gets a small sandbox of its own:
# no network, and nothing from /home except the task folder and its git folder.
set -euo pipefail

name=${1:?usage: bigpace-git <task> <git arguments...>}
shift
[[ $name =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || { echo "bigpace-git: bad task name" >&2; exit 64; }
work=$HOME/work/$name gitdir=$HOME/git/$name
[[ -d $work && -d $gitdir ]] || { echo "bigpace-git: no such task: $name" >&2; exit 66; }

# Runs inside the sandbox: <work> <gitdir> <git arguments...>
# Git looks inside nested repositories and obeys their settings. One is let be only where git never
# looks: in a folder it ignores and tracks nothing in, such as one a test leaves in build output.
# Any other is refused, submodules included.
guarded='
set -euo pipefail
work=$1 gitdir=$2
shift 2
git=(git --git-dir="$gitdir" --work-tree="$work" -c core.hooksPath=/dev/null -c core.fsmonitor=false)
find . -mindepth 2 -name .git -prune -print0 >/tmp/nested
while IFS= read -r -d "" found; do
  folder=${found%/.git}
  "${git[@]}" check-ignore -q -- "$folder" &&
    tracked=$("${git[@]}" --literal-pathspecs ls-files -- "$folder") && [[ -z $tracked ]] ||
    { echo "bigpace-git: refusing, nested repository: $work/${found#./}" >&2; exit 65; }
done </tmp/nested
exec "${git[@]}" "$@"
'

exec bwrap --die-with-parent --new-session --unshare-all \
  --ro-bind /usr /usr --ro-bind /etc /etc \
  --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
  --proc /proc --dev /dev --tmpfs /tmp --tmpfs /home \
  --bind "$work" "$work" --bind "$gitdir" "$gitdir" \
  --clearenv --setenv PATH /usr/bin:/bin --setenv HOME /tmp --setenv LANG C.UTF-8 \
  --chdir "$work" \
  bash -c "$guarded" bigpace-git "$work" "$gitdir" "$@"
