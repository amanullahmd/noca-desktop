#!/bin/sh
# Runs once inside a container: local TLS certificate, access token, viewer password.
set -e
cd /secrets
[ -f service-token ] && { echo "secrets already exist"; exit 0; }
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=NOCA local CA" -keyout ca-key.pem -out ca.pem \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj "/CN=desktop" -keyout server-key.pem -out s.csr 2>/dev/null
printf "subjectAltName=DNS:${HOST_NAME:-desktop},DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE\n" > e
openssl x509 -req -in s.csr -CA ca.pem -CAkey ca-key.pem -CAcreateserial -days 3650 -extfile e -out server-cert.pem 2>/dev/null
rm -f s.csr e ca.srl ca-key.pem
openssl rand -hex 32 | tr -d '\n' > service-token
openssl rand -hex 4 | tr -d '\n' > vnc-password
chmod 644 server-key.pem ca.pem server-cert.pem service-token vnc-password  # read by the unprivileged desktop user
echo "secrets created"
