#!/usr/bin/env bash
# Demo reproducible: simulación de 500 commits y una bisección real sobre un repo git armado acá.
set -euo pipefail
bin="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
rm -rf demo-out && mkdir -p demo-out

echo "### 500 commits, el test falla el 30 % de las veces en commits malos (400 ensayos)"
echo "--- tasa conocida (del historial de CI)"
"$bin" simulate --known-rate --good-fail-rate 0 --retries 10,12,13,15
echo "--- tasa estimada por fbisect, confianza 0,98"
"$bin" simulate --good-fail-rate 0 --confidence 0.98 --retries 13
echo "--- además, 2 % de falsos rojos en commits buenos"
"$bin" simulate --known-rate --good-fail-rate 0.02 --retries 10,13,15,20

echo
echo "### repo real: 60 commits, desde c41 la prueba falla ~30 % de las veces"
repo=demo-out/repo
mkdir -p "$repo"
(
  cd "$repo"
  git init -q -b main
  git config user.email demo@example.com && git config user.name demo
  export GIT_AUTHOR_DATE="2026-01-01T00:00:00Z" GIT_COMMITTER_DATE="2026-01-01T00:00:00Z"
  for i in $(seq 0 59); do
    echo "$i" > n
    [ "$i" -eq 41 ] && touch bug && git add bug
    git add n && git commit -qm "c$i"
  done
  git tag v0 HEAD~59
)
echo 0 > demo-out/counter
counter="$(cd demo-out && pwd)/counter"
# Pseudoazar reproducible: la corrida n falla si bug existe y (n·37+11) mod 10 < 3.
test_cmd="n=\$(cat $counter); echo \$((n+1)) > $counter; [ -f bug ] && [ \$(( (n*37+11) % 10 )) -lt 3 ] && exit 1; exit 0"
(cd "$repo" && "$bin" run --good v0 --fail-rate 0.25 -- "$test_cmd")
