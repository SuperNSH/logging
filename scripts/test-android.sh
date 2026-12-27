#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
binaries=$1
device=/data/local/tmp/nsh-logging

test -s "$binaries"
adb logcat -G 16M
adb logcat -c
adb shell mkdir -p "$device"
while read -r binary; do
  name=$(basename "$binary")
  adb push "$binary" "$device/$name" > /dev/null
  adb shell "cd $device && chmod +x $name && TMPDIR=$device ./$name" < /dev/null
done < "$binaries"

os_log=$(mktemp)
adb logcat -d > "$os_log"
grep 'nsh-logging-os-log-marker password=\[REDACTED\]' "$os_log"
if grep 'nsh-logging-os-log-marker password=hunter2' "$os_log"; then exit 1; fi

adb logcat -c
(cd examples/tsx-app && nsh test --target android tests/roundtrip.test.tsx)
adb logcat -d -s 'trip:*' > "$os_log"
grep 'nsh-logging-app-marker password=\[REDACTED\]' "$os_log"
! grep hunter2 "$os_log"
