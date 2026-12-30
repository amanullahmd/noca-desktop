#!/bin/bash
set -euo pipefail
umask 077
mkdir -p ~/creds
cp /secrets/{server-cert.pem,server-key.pem,ca.pem,service-token} ~/creds/
tigervncpasswd -f < /secrets/vnc-password > ~/creds/vncpasswd
rm -f /tmp/.X1-lock /tmp/.X11-unix/X1
export DISPLAY=:1 XAUTHORITY=$HOME/.Xauthority
export XDG_RUNTIME_DIR=/tmp/runtime-noca; mkdir -p "$XDG_RUNTIME_DIR"
touch "$XAUTHORITY"; xauth add :1 . "$(openssl rand -hex 16)"
umask 022
Xvnc :1 -geometry 1280x800 -depth 24 -auth "$XAUTHORITY" -localhost -rfbport 5901 \
  -SecurityTypes VncAuth -PasswordFile ~/creds/vncpasswd -AlwaysShared &
for i in $(seq 1 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.2; done
websockify --web=/usr/share/novnc 6080 127.0.0.1:5901 &
exec dbus-run-session -- session.sh
