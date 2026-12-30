#!/bin/bash
# Desktop session, then NVIDIA's own launcher for the three controllers.
gsettings set org.gnome.desktop.interface toolkit-accessibility true || true
xfce4-session &
sleep 4
export NOCA_SERVICE_TLS_CERT_FILE=~/creds/server-cert.pem NOCA_SERVICE_TLS_KEY_FILE=~/creds/server-key.pem
export NOCA_SERVICE_TLS_CA_FILE=~/creds/ca.pem NOCA_SERVICE_AUTH_TOKEN_FILE=~/creds/service-token
cd /opt/noca-bundle && bash ./run_executables.sh || echo "CONTROLLER START FAILED"
wait
