#!/usr/bin/env bash
# Installed as `screenshot`. Takes a picture of a page with a headless browser, for an agent to
# look at with its Read tool. It runs inside the command sandbox, where nothing but this machine
# can be reached.
#   screenshot <address or html file> [name] [--size 1280x800] [--serve '<command>']
# --serve starts the app first and stops it afterwards: each command of an agent has a network of
# its own, so a server must run in the same one as the browser.
set -euo pipefail
browser=/opt/bigpace-browser/chrome-headless-shell

usage() {
  echo "usage: screenshot <address or html file> [name] [--size 1280x800] [--serve '<command>']" >&2
  exit 64
}

page= name=shot size=1280x800 serve=
while (($#)); do
  case $1 in
    --size) size=${2:?}; shift 2 ;;
    --serve) serve=${2:?}; shift 2 ;;
    -*) usage ;;
    *)
      if [[ -z $page ]]; then page=$1; else name=$1; fi
      shift
      ;;
  esac
done
[[ -n $page && $size =~ ^[0-9]{2,4}x[0-9]{2,4}$ ]] || usage
name=${name%.png}
[[ $name =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] ||
  { echo "screenshot: a name has letters, digits, dots and dashes" >&2; exit 64; }
[[ -x $browser ]] || { echo "screenshot: there is no browser in this sandbox" >&2; exit 69; }
[[ $page == *://* ]] || page=file://$(realpath -e -- "$page")

# in the task folder, where the agent's file tools can read it; git never sees what is in it
out=$PWD/.bigpace-screenshots
mkdir -p "$out"
echo '*' >"$out/.gitignore"

mkdir -p "${TMPDIR:-/tmp}"
own=$(mktemp -d "${TMPDIR:-/tmp}/screenshot.XXXXXX")
server=
finish() {
  # all that the server started ends with it
  [[ -z $server ]] || kill -- "-$server" 2>/dev/null || true
  rm -rf "$own"
}
trap finish EXIT

if [[ -n $serve ]]; then
  setsid bash -c "$serve" >"$out/server.log" 2>&1 </dev/null &
  server=$!
  answered=
  for _ in $(seq 120); do
    if curl -s -o /dev/null --noproxy '*' --max-time 2 "$page"; then
      answered=yes
      break
    fi
    kill -0 "$server" 2>/dev/null || break
    sleep 0.5
  done
  if [[ -z $answered ]]; then
    echo "screenshot: nothing answered at $page. The server said:" >&2
    tail -n 20 "$out/server.log" >&2
    exit 1
  fi
fi

rm -f "$out/$name.png"
# the browser's own sandbox needs what the sandbox around it doesn't give
HOME=$own timeout 60 "$browser" --no-sandbox --disable-gpu --disable-dev-shm-usage \
  --no-proxy-server --hide-scrollbars --user-data-dir="$own/profile" \
  --window-size="${size/x/,}" --virtual-time-budget=5000 \
  --screenshot="$out/$name.png" "$page" >"$out/browser.log" 2>&1 || true
if [[ ! -s $out/$name.png ]]; then
  echo "screenshot: the browser took no picture:" >&2
  tail -n 20 "$out/browser.log" >&2
  exit 1
fi
echo "saved .bigpace-screenshots/$name.png ($size); open it with the Read tool"
