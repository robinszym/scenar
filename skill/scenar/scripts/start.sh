#!/bin/sh
# Starts Scenar, the site and its shared stories in one process, on
# http://localhost:$SCENAR_PORT (8093), unless it already runs there, and
# prints that address. Stories are kept in ~/.scenar/stories.
skill=$(cd "$(dirname "$0")/.." && pwd)
port=${SCENAR_PORT:-8093}
url=http://localhost:$port
up() { curl -s -m 2 "$url/" | grep -q '<title>Scenar'; }
if up; then echo "$url"; exit 0; fi
bin="$skill/bin/$(uname -s)-$(uname -m)"
if [ ! -x "$bin/scenar-server" ]; then
  echo "Pas de scenar-server pour $(uname -s)-$(uname -m) dans $skill/bin : reconstruis le skill avec skill/build.sh du dépôt scenar." >&2
  exit 1
fi
mkdir -p "$HOME/.scenar"
SCENAR_SITE="$skill/site" SCENAR_DATA="${SCENAR_DATA:-$HOME/.scenar/stories}" SCENAR_PORT=$port \
  nohup "$bin/scenar-server" >"$HOME/.scenar/server.log" 2>&1 &
for _ in 1 2 3 4 5 6 7 8 9 10; do
  if up; then echo "$url"; exit 0; fi
  sleep 0.5
done
echo "Scenar ne démarre pas ; voir $HOME/.scenar/server.log" >&2
exit 1
