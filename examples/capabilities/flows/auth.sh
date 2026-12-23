#!/usr/bin/env bash
# Signing in (ferrotwin-auth) on Android, where sign-in.yaml can't reach: another app's redirect, the
# activity made again under the browser, the app left, opened again, and opened by another app.
#
#   examples/capabilities/flows/auth.sh [OUT]
#
# (OUT: screenshot prefix, default target/capabilities/auth.) The capabilities example is installed on
# an emulator with a browser and a network. MAESTRO: the command (default `maestro`).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=dev.ferrotwin.capabilities
out=${1:-target/capabilities/auth}
read -r -a maestro <<<"${MAESTRO:-maestro}"
device=${ANDROID_SERIAL:-$(adb devices | awk 'NR > 1 && $2 == "device" {print $1; exit}')}
[ -n "$device" ] || { echo "auth.sh: no Android emulator (adb devices)" >&2; exit 2; }
export ANDROID_SERIAL=$device
mkdir -p "$(dirname "$out")"
flow() { local name=$1; shift; "${maestro[@]}" --device "$device" test "$@" "$here/auth-$name.yaml"; }
ended() { flow is -e STATUS="$1" -e OUT="$out-$2"; }
# As any app could.
redirect() { adb shell am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "'$app:/signed-in?code=forged&state=forged'" >/dev/null; sleep 2; }
home() { adb shell input keyevent KEYCODE_HOME; sleep 2; }
# The page, once it has loaded, with its first field focused.
ask() { flow ask "$@"; sleep 8; }
# The form on it, as the user it suggests, a key at a time: a slow phone mixes them up.
sign_in() {
  local key
  for key in "text bob" "keyevent KEYCODE_TAB" "text bob" "keyevent KEYCODE_ENTER"; do adb shell input $key; sleep 2; done
}
font_scale() { adb shell settings put system font_scale "$1"; sleep 8; }
cleanup() { adb shell settings put system font_scale 1.0 || true; }
trap cleanup EXIT
signed_in='Signed in .ID token: yes, refresh token: yes.'

# The activity is made again under the browser (the example doesn't rotate; the text size does it).
ask
font_scale 1.1
sign_in
ended "$signed_in" recreated
# With nothing under way, a redirect changes nothing.
redirect
ended "$signed_in" uninvited
font_scale 1.0

# Left for another app and back, the page is still there.
ask
home
adb shell am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p $app -n $app/.MainActivity >/dev/null; sleep 2
sign_in
ended "$signed_in" left

# A redirect that isn't the server's: the page stays, and the sign-in with it.
ask
redirect
sign_in
ended "$signed_in" forged

# The app opened again over the page, by a start unlike its first, which is a second activity: nobody
# is on the page any more, and another sign-in can start.
ask
adb shell am start -n $app/.MainActivity -a "$app.AGAIN" >/dev/null; sleep 2
ended 'Not signed in: cancelled' opened-again

# The app opened inside another's task, as a link in a chat app can: the redirect finds the page there.
adb shell pm clear $app >/dev/null
adb shell am start -a android.settings.SETTINGS >/dev/null; sleep 3
task=$(adb shell dumpsys activity activities | grep -E 'topResumedActivity|mResumedActivity' | grep -m 1 settings | grep -oE ' t[0-9]+' | tr -d ' t')
adb shell am start --task "$task" -n $app/.MainActivity >/dev/null
ask -e LAUNCH=no
adb shell dumpsys activity activities >"$out-task.txt"
sign_in
ended "$signed_in" other-task
echo "auth.sh: ok"
