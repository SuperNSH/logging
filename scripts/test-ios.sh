#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

udid=$(xcrun simctl list devices available -j | python3 -I -c '
import json, sys
devices = json.load(sys.stdin)["devices"]
print(next(d["udid"] for runtime, items in sorted(devices.items(), reverse=True) if "iOS" in runtime for d in items if "iPhone" in d["name"]))')
xcrun simctl boot "$udid"
xcrun simctl bootstatus "$udid"

binaries=$(mktemp)
cargo test -p nsh-logging --all-features --target aarch64-apple-ios-sim --no-run --message-format=json | python3 -I -c '
import json, sys
for line in sys.stdin:
    message = json.loads(line)
    if message.get("executable") and message["profile"]["test"]:
        print(message["executable"])' > "$binaries"
test -s "$binaries"
while read -r binary; do
  xcrun simctl spawn "$udid" "$binary" < /dev/null
done < "$binaries"

(cd examples/tsx-app && nsh test --target ios tests/roundtrip.test.tsx)

os_log=$(mktemp)
xcrun simctl spawn "$udid" log show --last 30m --info --debug --style compact \
  --predicate 'subsystem == "dev.supernsh.logging"' > "$os_log"
grep 'nsh-logging-os-log-marker password=\[REDACTED\]' "$os_log"
grep 'nsh-logging-app-marker password=\[REDACTED\]' "$os_log"
! grep hunter2 "$os_log"
