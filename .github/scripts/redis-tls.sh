#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Start a throwaway Redis or Valkey that speaks only TLS, for crates/persistant-redis/tests/tls.rs.
#
#   bash .github/scripts/redis-tls.sh <container-name> <host-port> <ca-out.pem> <image> <server-binary> <cli>
#
# Makes a private CA and a leaf certificate for `localhost` / 127.0.0.1 with the host's openssl,
# copies them into the container before it starts, and waits until it answers over TLS.
set -euo pipefail

name=${1:?container name}
port=${2:?host port}
ca_out=${3:?path for the CA certificate (PEM)}
image=${4:?image}
server=${5:?server binary (redis-server or valkey-server)}
cli=${6:?client binary (redis-cli or valkey-cli)}

certs=$(mktemp -d)
trap 'rm -rf "$certs"' EXIT
(
    cd "$certs"
    # MSYS would rewrite "/CN=..." into a Windows path.
    export MSYS_NO_PATHCONV=1
    openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=persistant-test-ca" \
        -addext "basicConstraints=critical,CA:TRUE" -out ca.crt -keyout ca.key 2>/dev/null
    openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -out server.csr -keyout server.key 2>/dev/null
    printf "subjectAltName=DNS:localhost,IP:127.0.0.1\nbasicConstraints=CA:FALSE\n" > ext.cnf
    openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 2 \
        -extfile ext.cnf -out server.crt 2>/dev/null
    # The server runs as its own user and must be able to read a throwaway key.
    chmod 644 server.key
)

docker rm -f "$name" >/dev/null 2>&1 || true
MSYS_NO_PATHCONV=1 docker create --name "$name" -p "127.0.0.1:${port}:6379" "$image" \
    "$server" --port 0 --tls-port 6379 --tls-auth-clients no \
    --tls-cert-file /tls/server.crt --tls-key-file /tls/server.key --tls-ca-cert-file /tls/ca.crt >/dev/null
mkdir "$certs/tls"
cp "$certs/ca.crt" "$certs/server.crt" "$certs/server.key" "$certs/tls/"
chmod 755 "$certs/tls"
(cd "$certs" && MSYS_NO_PATHCONV=1 docker cp tls "$name:/")
docker start "$name" >/dev/null

ready=no
for _ in $(seq 1 60); do
    if MSYS_NO_PATHCONV=1 docker exec "$name" "$cli" --tls --cacert /tls/ca.crt ping 2>/dev/null | grep -qx PONG; then
        ready=yes
        break
    fi
    sleep 1
done
if [ "$ready" != yes ]; then
    echo "redis-tls: the server did not answer over TLS" >&2
    docker logs "$name" >&2 || true
    exit 1
fi
cp "$certs/ca.crt" "$ca_out"
echo "redis-tls: $name listening on 127.0.0.1:${port}, CA certificate at $ca_out"
