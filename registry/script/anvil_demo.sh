#!/bin/sh
# Local anvil demo of CairnKeyRegistry. LOCAL ANVIL ONLY: it starts its own anvil on
# the loopback interface, talks to nothing else, and stops anvil on exit. It deploys
# the contract with anvil's unlocked first dev account (no key is typed or stored),
# appends the entries of test/fixtures/entries.json, prints each receipt's gasUsed
# (the full transaction: intrinsic + calldata + execution), and checks that the
# on-chain checkpoint equals the head the Rust client computed for the same log.
#
# Usage: sh registry/script/anvil_demo.sh   (needs forge, cast, anvil, python3.11)
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
PORT=${ANVIL_PORT:-8546}
RPC="http://127.0.0.1:$PORT"
FIXTURE="$ROOT/test/fixtures/entries.json"
mkdir -p "$ROOT/cache"

anvil --host 127.0.0.1 --port "$PORT" --silent &
ANVIL_PID=$!
trap 'kill "$ANVIL_PID" 2>/dev/null || true' EXIT INT TERM

tries=0
until cast chain-id --rpc-url "$RPC" >/dev/null 2>&1; do
  tries=$((tries + 1))
  if [ "$tries" -gt 100 ]; then echo "anvil did not start" >&2; exit 1; fi
  sleep 0.1
done

FROM=$(cast rpc --rpc-url "$RPC" eth_accounts | python3.11 -I -c 'import json,sys; print(json.load(sys.stdin)[0])')

ADDR=$(forge create --root "$ROOT" "$ROOT/src/CairnKeyRegistry.sol:CairnKeyRegistry" \
  --rpc-url "$RPC" --unlocked --from "$FROM" --broadcast --json \
  | python3.11 -I -c 'import json,sys; print(json.load(sys.stdin)["deployedTo"])')
echo "deployed (local anvil only): $ADDR"

python3.11 -I - "$FIXTURE" > "$ROOT/cache/anvil_entries.txt" <<'EOF'
import json, sys
f = json.load(open(sys.argv[1]))
for e in f["entries"]:
    print(e["identity"], e["version"], e["bundleHash"], e["signature"])
EOF

i=0
while read -r id version hash sig; do
  if [ "$hash" = "0x0000000000000000000000000000000000000000000000000000000000000000" ]; then
    out=$(cast send --rpc-url "$RPC" --unlocked --from "$FROM" --json "$ADDR" \
      "revoke(bytes32,uint64,bytes)" "$id" "$version" "$sig")
    kind=revoke
  else
    out=$(cast send --rpc-url "$RPC" --unlocked --from "$FROM" --json "$ADDR" \
      "publish(bytes32,uint64,bytes32,bytes)" "$id" "$version" "$hash" "$sig")
    kind=publish
  fi
  gas=$(printf '%s' "$out" | python3.11 -I -c 'import json,sys; r=json.load(sys.stdin); print(r["status"], int(r["gasUsed"], 16))')
  siglen=$(( (${#sig} - 2) / 2 ))
  echo "entry $i: $kind, signature $siglen bytes, receipt status and gasUsed: $gas"
  i=$((i + 1))
done < "$ROOT/cache/anvil_entries.txt"

CP=$(cast call --rpc-url "$RPC" "$ADDR" "checkpoint()(uint64,bytes32)" | tr '\n' ' ')
echo "on-chain checkpoint: $CP"
python3.11 -I - "$FIXTURE" "$CP" <<'EOF'
import json, sys
f = json.load(open(sys.argv[1]))
count, head = sys.argv[2].split()[:2]
ok = int(count) == f["count"] and head.lower() == f["head"].lower()
print("matches the Rust client's checkpoint:", ok)
sys.exit(0 if ok else 1)
EOF
