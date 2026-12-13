#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Grants the current user TEMPORARY read access to the board (run on the host).
# Changes nothing permanently: after re-plugging or a reboot the access is gone -> run again.
# Asks for the sudo password (setfacl on /dev/hidrawN needs root).
set -eu
user=$(id -un)
found=0
for h in /sys/class/hidraw/hidraw*; do
    [ -e "$h/device/uevent" ] || continue
    if grep -q '^HID_ID=0003:000017B5:00000010$' "$h/device/uevent"; then
        node="/dev/${h##*/}"
        sudo setfacl -m "u:$user:r" "$node"
        echo "Read access for $user on $node granted (until the board is unplugged)."
        getfacl -p "$node" 2>/dev/null | grep "^user:$user:"
        found=1
    fi
done
[ "$found" = 1 ] || { echo "Board (17b5:0010) not found - plugged in?" >&2; exit 2; }
