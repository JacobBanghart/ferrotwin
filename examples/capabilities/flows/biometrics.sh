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
ask() { flow tap -e BUTTON="$1" -e BEFORE=$answers; sleep 3; }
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
  face match
  # On a phone, the first time, iOS asks whether the app may. The simulator (iOS 26.5) doesn't, nor
  # does it hold to a refusal: Denied is for a real iPhone.
  ended Unlocked match

  # A face that isn't theirs: iOS asks what to do.
  ask bio-unlock
  face nomatch
  flow again -e PRESS='Not now'
  ended 'Still locked: cancelled' cancelled
  ask bio-unlock
  face nomatch
  flow again -e PRESS='Try Face ID Again'
  sleep 2
  face match
  ended Unlocked again
  # When iOS stops offering another try is for a real iPhone: the simulator goes on.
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
  if [ "$(adb shell getprop ro.build.version.sdk)" -ge 28 ]; then
    adb shell am start -a android.settings.FINGERPRINT_ENROLL >/dev/null
  else
    # Not for other apps to open: only root may.
    adb root >/dev/null; adb wait-for-device
    adb shell am start -n com.android.settings/.fingerprint.FingerprintEnrollIntroduction >/dev/null
  fi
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

# The activity is made again under what's over it (the example doesn't rotate; the text size does it).
recreate() { adb shell settings put system font_scale "$1"; sleep 3; }
home() { adb shell input keyevent KEYCODE_HOME; sleep 2; }
# As Maestro opened it, which brings back what was there.
back_to_app() { adb shell am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p $app -n $app/.MainActivity >/dev/null; sleep 2; }
# From the launcher, which Android takes for another start: a second activity, over the first.
open_again() { adb shell monkey -p $app -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1; sleep 2; }
cleanup() {
  adb shell locksettings clear --old $pin || true
  adb shell settings put system font_scale 1.0 || true
} >/dev/null

trap cleanup EXIT
adb shell locksettings set-pin $pin
# Straight to the PIN. (Android 9 can't tell that there's no fingerprint before it asks.)
answers=0
flow open -e CAN='Fingerprint: .*, or PIN: Ready'
ask bio-unlock-pin
enter_pin
ended Unlocked pin-only
enrol
answers=0
flow open -e CAN='Fingerprint: Ready, or PIN: Ready'
ask bio-unlock
touch_sensor 1
ended Unlocked match

flow press -e BUTTON=bio-unlock -e PRESS='(?i)Not now'
ended 'Still locked: cancelled' cancelled

ask bio-unlock
adb shell input keyevent KEYCODE_BACK
ended 'Still locked: cancelled' back

# The system takes the prompt down.
ask bio-unlock
home
back_to_app
ended 'Still locked: cancelled' behind

ask bio-unlock
recreate 1.1
touch_sensor 1
ended Unlocked recreated

# The prompt's button for the PIN, in the system's words, or before Android 11 the library's.
press_pin() { flow press -e BUTTON=bio-unlock-pin -e PRESS='(?i)Use (PIN|password)'; sleep 2; }
press_pin
enter_pin
ended Unlocked pin

# Before Android 11 the PIN is a screen of its own. The app's activity is made again under it; and
# it's still there after a trip home, unless Android opens the app a second time.
if [ "$(adb shell getprop ro.build.version.sdk)" -lt 30 ]; then
  press_pin
  recreate 1.0
  enter_pin
  ended Unlocked pin-recreated
  press_pin
  home
  back_to_app
  enter_pin
  ended Unlocked pin-kept
  press_pin
  home
  open_again
  ended 'Still locked: cancelled' pin-opened-again
  press_pin
  adb shell input keyevent KEYCODE_BACK; sleep 1
  # The first may only have closed the keyboard.
  if grep -q 'password="true"' <<<"$(screen)"; then adb shell input keyevent KEYCODE_BACK; fi
  ended 'Still locked: cancelled' pin-back
fi

# Fingers that don't match: the prompt stays up until Android has had enough, for a while. The PIN
# still passes.
ask bio-unlock
for _ in 1 2 3 4 5; do touch_sensor 9; sleep 1; done
ended 'Still locked: locked after too many tries' locked-out
ask bio-unlock-pin
# Straight to the PIN, or by the button if the lockout is over by now.
at=$(middle "$(screen)" 'Use PIN|USE PIN|Use password|USE PASSWORD')
[ -z "$at" ] || adb shell input tap $at
sleep 2
enter_pin
ended Unlocked pin-locked-out
echo "biometrics.sh: ok"
