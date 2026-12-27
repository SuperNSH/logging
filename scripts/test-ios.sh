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

os_log=$(mktemp)
took_the_line() {
  xcrun simctl spawn "$udid" log show --last 15m --info --debug --style compact \
    --predicate 'subsystem == "dev.supernsh.logging"' > "$os_log"
  grep "$1 password=\\[REDACTED\\]" "$os_log"
  if grep hunter2 "$os_log"; then exit 1; fi
}
took_the_line nsh-logging-os-log-marker

# why: macOS has no timeout command, and a stuck simulator would hold the runner for hours.
(cd examples/tsx-app && perl -e 'alarm shift; exec @ARGV' 2700 nsh test -v --target ios --device "$udid" tests/roundtrip.test.tsx)
took_the_line nsh-logging-app-marker
