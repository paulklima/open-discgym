#!/bin/sh
# Manages the system configuration open-discgym needs on Linux (run on the machine the board is plugged into).
#
#   tools/system/system-config.sh status       what is installed, and can this user read the board?
#   tools/system/system-config.sh install      install all items (asks for sudo)
#   tools/system/system-config.sh uninstall    remove all items again (asks for sudo)
#   add --dry-run to install/uninstall to only print the commands
#
# Items (one line each: name | file in this repository | target on the system | hook after change):
ITEMS='
udev-rule|70-mft-challenge-disc.rules|/etc/udev/rules.d/70-mft-challenge-disc.rules|udev_reload
'
# For tests: SYSTEM_ROOT prefixes every target path, SUDO replaces "sudo", HOOKS=0 skips hooks.
set -eu
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
ROOT="${SYSTEM_ROOT:-}"
SUDO="${SUDO-sudo}"
HOOKS="${HOOKS:-1}"
DRY=0

run() { # prints and runs a privileged command
  echo "  \$ ${SUDO:+$SUDO }$*"
  [ "$DRY" = 1 ] || $SUDO "$@"
}

udev_reload() {
  [ "$HOOKS" = 1 ] || return 0
  run udevadm control --reload-rules
  # re-applies the rules to the board if it is plugged in, so no re-plug is needed
  run udevadm trigger --action=change --subsystem-match=hidraw --subsystem-match=usb
}

items() { echo "$ITEMS" | grep '|' ; }

state() { # name src dst -> missing | current | differs
  if [ ! -e "$ROOT$3" ]; then echo missing
  elif cmp -s "$REPO/$2" "$ROOT$3"; then echo current
  else echo differs; fi
}

board_access() {
  for d in /sys/class/hidraw/hidraw*; do
    [ -e "$d/device/uevent" ] || continue
    if grep -qi '^HID_ID=0003:000017B5:00000010' "$d/device/uevent"; then
      node="/dev/$(basename "$d")"
      if [ ! -e "$node" ]; then echo "board: $(basename "$d") in sysfs, but $node does not exist (container or sandbox?)"
      elif [ -r "$node" ]; then echo "board: $node, readable by $(id -un)"
      else echo "board: $node, NOT readable by $(id -un) (install, or run tools/sensor/grant-access.sh)"; fi
      return
    fi
  done
  echo "board: not plugged in"
}

cmd_status() {
  items | while IFS='|' read -r name src dst hook; do
    case "$(state "$name" "$src" "$dst")" in
      missing) echo "$name: not installed ($dst)";;
      current) echo "$name: installed, up to date ($dst)";;
      differs) echo "$name: installed, DIFFERS from the repository version ($dst) - run install to update";;
    esac
  done
  board_access
}

cmd_install() {
  items | while IFS='|' read -r name src dst hook; do
    if [ "$(state "$name" "$src" "$dst")" = current ]; then echo "$name: already up to date"; continue; fi
    echo "$name: installing $dst"
    run install -D -m 0644 "$REPO/$src" "$ROOT$dst"
    $hook
  done
}

cmd_uninstall() {
  items | while IFS='|' read -r name src dst hook; do
    if [ ! -e "$ROOT$dst" ]; then echo "$name: not installed"; continue; fi
    echo "$name: removing $dst"
    run rm -f "$ROOT$dst"
    $hook
  done
  echo "Note: access already granted to a plugged-in board stays until it is re-plugged."
}

[ "${2:-}" = "--dry-run" ] && DRY=1
case "${1:-}" in
  status) cmd_status;;
  install) cmd_install;;
  uninstall) cmd_uninstall;;
  *) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 64;;
esac
