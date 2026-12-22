#!/usr/bin/env bash
# Biometrics (ferrotwin-biometrics) with the system's own prompts: Maestro taps, and this script is
# the finger or the face, which Maestro can't be.
#
#   examples/capabilities/flows/biometrics.sh [OUT]             an Android emulator
#   examples/capabilities/flows/biometrics.sh ios UDID [OUT]    an iOS simulator (scripts/ios-flows runs it)
#
# ios-flows: runs this
#
# (OUT: screenshot prefix, default target/capabilities/biometrics.) The capabilities example is
# installed. Android: an emulator with no screen lock; it gets a PIN and a fingerprint, and loses
# both at the end. MAESTRO: the command (default `maestro`).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=dev.ferrotwin.capabilities
pin=1234
read -r -a maestro <<<"${MAESTRO:-maestro}"
if [ "${1:-}" = ios ]; then
  platform=ios device=${2:?biometrics.sh ios UDID} out=${3:-target/capabilities/biometrics}
else
  platform=android out=${1:-target/capabilities/biometrics}
  device=${ANDROID_SERIAL:-$(adb devices | awk 'NR > 1 && $2 == "device" {print $1; exit}')}
  [ -n "$device" ] || { echo "biometrics.sh: no Android emulator (adb devices)" >&2; exit 2; }
  export ANDROID_SERIAL=$device
fi
mkdir -p "$(dirname "$out")"

flow() { local name=$1; shift; "${maestro[@]}" --device "$device" test "$@" "$here/biometrics-$name.yaml"; }
answers=0
ask() { flow tap -e BUTTON="$1"; sleep 3; }
# How the prompt ended: `ended STATUS SCREENSHOT`.
ended() { answers=$((answers + 1)); flow is -e STATUS="$1" -e ANSWERS=$answers -e OUT="$out-$2"; }

if [ $platform = ios ]; then
  sim() { xcrun simctl spawn "$device" notifyutil "$@"; }
  face() { sim -p "com.apple.BiometricKit_Sim.pearl.$1"; } # match, nomatch
  enrolled() { sim -s com.apple.BiometricKit.enrollmentChanged "$1"; sim -p com.apple.BiometricKit.enrollmentChanged; }

  enrolled 0
  flow open -e CAN='Face: NotEnrolled, .*'
  ask bio-unlock
  ended 'Still locked: no biometrics are set up on this phone' none

  enrolled 1
  answers=0
  flow open -e CAN='Face: Ready, or PIN: Ready'
  ask bio-unlock
  # The first time, iOS asks whether the app may.
  flow allow -e ANSWER='OK|Allow'
  sleep 2
  face match
  ended Unlocked match
  ( while :; do sleep 5; face nomatch || true; done ) & faces=$!
  trap 'kill $faces 2>/dev/null || true' EXIT
  flow press -e BUTTON=bio-unlock -e PRESS='Not now'
  kill $faces; trap - EXIT
  ended 'Still locked: cancelled' cancelled
  ask bio-unlock
  face match
  ended Unlocked again

  # A fresh install asks again, and is refused.
  answers=0
  flow open -e CAN='Face: Ready, or PIN: Ready'
  ask bio-unlock
  flow allow -e ANSWER="Don.t Allow"
  ended 'Still locked: the app may not use Face ID' denied
  echo "biometrics.sh: ok"
  exit
fi

touch_sensor() { adb emu finger touch "$1" >/dev/null; sleep 1; adb emu finger remove >/dev/null; } # 1 is enrolled
screen() { adb exec-out uiautomator dump /dev/tty 2>/dev/null || true; }
# The middle of the first node on SCREEN whose text matches.
middle() {
  grep -oE "text=\"($2)\"[^>]*bounds=\"[^\"]*\"" <<<"$1" | head -n 1 |
    sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]"/\1 \2 \3 \4/' | awk '{print int(($1 + $3) / 2), int(($2 + $4) / 2)}' || true
}
enter_pin() { adb shell input text $pin; adb shell input keyevent KEYCODE_ENTER; }
# Settings' own enrolment, which takes the PIN, its introductions and a dozen touches.
enrol() {
  adb shell am start -a android.settings.FINGERPRINT_ENROLL >/dev/null
  local now at
  for _ in $(seq 60); do
    sleep 1
    now=$(screen)
    if grep -qE 'password="true"' <<<"$now"; then enter_pin; sleep 2; continue; fi
    at=$(middle "$now" 'Done|DONE')
    if [ -n "$at" ]; then adb shell input tap $at; sleep 2; return; fi
    at=$(middle "$now" 'More|MORE|I agree|I AGREE|Next|NEXT|Start|START|Agree|Continue')
    if [ -n "$at" ]; then adb shell input tap $at; else touch_sensor 1; fi
  done
  echo "biometrics.sh: couldn't enrol a fingerprint; the screen was:" >&2
  screen >&2
  return 1
}

adb shell svc power stayon true
flow open -e CAN='Fingerprint: NotEnrolled, or PIN: NotEnrolled'
ask bio-unlock
ended 'Still locked: no biometrics are set up on this phone' none

trap 'adb shell locksettings clear --old $pin >/dev/null; adb shell cmd uimode night no >/dev/null' EXIT
adb shell locksettings set-pin $pin
enrol
answers=0
flow open -e CAN='Fingerprint: Ready, or PIN: Ready'
ask bio-unlock
touch_sensor 1
ended Unlocked match

flow press -e BUTTON=bio-unlock -e PRESS='Not now'
ended 'Still locked: cancelled' cancelled

ask bio-unlock
adb shell input keyevent KEYCODE_BACK
ended 'Still locked: cancelled' back

# Another app comes to the front: the system takes the prompt down.
ask bio-unlock
adb shell am start -a android.settings.SETTINGS >/dev/null
sleep 3
adb shell monkey -p $app -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
ended 'Still locked: cancelled' behind

# The activity is made again under the prompt (the example doesn't rotate; dark mode does it too).
ask bio-unlock
adb shell cmd uimode night yes >/dev/null
sleep 3
touch_sensor 1
ended Unlocked recreated

flow press -e BUTTON=bio-unlock-pin -e PRESS='(?i)Use PIN'
sleep 2
enter_pin
ended Unlocked pin

# Fingers that don't match: the prompt stays up until Android has had enough. Last: it's locked for
# a while after.
ask bio-unlock
for _ in 1 2 3 4 5; do touch_sensor 9; sleep 1; done
ended 'Still locked: locked after too many tries' locked-out
echo "biometrics.sh: ok"
