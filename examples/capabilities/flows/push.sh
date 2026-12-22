#!/usr/bin/env bash
# Push notifications (ferrotwin-push), end to end but for the push services themselves: messages from
# "the server" with the app in front, in the background and not running, each notification tapped,
# and data that wakes the app (Android). Maestro can't send a push, so this script does, beside its flows.
#
#   examples/capabilities/flows/push.sh [OUT]             an Android emulator
#   examples/capabilities/flows/push.sh ios UDID [OUT]    an iOS simulator (scripts/ios-flows runs it)
#
# ios-flows: runs this
#
# (OUT: screenshot prefix, default target/capabilities/push.) The capabilities example is installed.
# Android: an emulator whose image has Google APIs, not Google Play: only root may send FCM's own
# broadcast, which is how a message reaches the app. iOS: `simctl push`. MAESTRO: the command
# (default `maestro`).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=dev.ferrotwin.capabilities
read -r -a maestro <<<"${MAESTRO:-maestro}"
if [ "${1:-}" = ios ]; then
  platform=ios device=${2:?push.sh ios UDID} out=${3:-target/capabilities/push}
else
  platform=android out=${1:-target/capabilities/push}
  device=${ANDROID_SERIAL:-$(adb devices | awk 'NR > 1 && $2 == "device" {print $1; exit}')}
  [ -n "$device" ] || { echo "push.sh: no Android emulator (adb devices)" >&2; exit 2; }
  export ANDROID_SERIAL=$device
  adb root >/dev/null; adb wait-for-device
  [ "$(adb shell id -u)" = 0 ] || { echo "push.sh: needs an emulator with root (a Google APIs image)" >&2; exit 2; }
fi
mkdir -p "$(dirname "$out")"
work=$(mktemp -d)
sender=
stop() { [ -z "$sender" ] || { kill "$sender" 2>/dev/null; wait "$sender" 2>/dev/null; } || true; sender=; }
trap 'stop; rm -rf "$work"' EXIT

flow() { "${maestro[@]}" --device "$device" test -e OUT="$out" "$here/$1.yaml"; }

n=0
# One message: `send alert|data TITLE ORDER`.
send() {
  n=$((n + 1))
  if [ $platform = ios ]; then
    printf '{"aps":{"alert":{"title":"%s","body":"From the server"},"sound":"default"},"order":"%s"}' "$2" "$3" >"$work/push.apns"
    xcrun simctl push "$device" $app "$work/push.apns" >/dev/null
  else
    # What FCM's servers send, as Google Play services hands it on. One tag for all: each replaces the
    # last, where several would be bundled, and a tap would only unfold them.
    local id="push-$$-$3-$n" note=()
    [ "$1" = data ] || note=(--es gcm.n.e 1 --es gcm.n.tag push --es gcm.n.title "'$2'" --es gcm.n.body "'From the server'")
    adb shell am broadcast --include-stopped-packages -a com.google.android.c2dm.intent.RECEIVE -p $app \
      --es google.message_id "$id" --es from 000000000000 --es order "$3" ${note[@]+"${note[@]}"} </dev/null >/dev/null
  fi
}
# The same message every few seconds while a flow runs: Maestro takes its time to start, and iOS
# shows a banner for only a moment.
flow_with() {
  local name=$1; shift
  ( while :; do send "$@" || true; sleep 7; done ) & sender=$!
  if ! flow "$name"; then stop; return 1; fi
  stop
}

# Another app in front: from here on the system shows a notification, not the app.
behind() {
  if [ $platform = android ]; then
    adb shell input keyevent KEYCODE_HOME
  else
    xcrun simctl launch "$device" com.apple.Preferences >/dev/null
  fi
  sleep 2
}

flow push-register
flow_with push-front alert Shipped 41
behind
flow_with push-tapped alert Arrived 42
behind
flow_with push-killed alert Refunded 43

# Data, with the app behind another: Rust runs, and the screen has it when the app comes back. Not on
# iOS: its simulator makes a background fetch of a push with content-available, without the message
# (any app's: Xcode 12's release notes, FB7625283, and so still in iOS 26.5).
if [ $platform = android ]; then
  behind
  send data - 44
  sleep 5
  flow push-data
fi
echo "push.sh: ok"
