#!/bin/sh
# The two clusters and their credentials exist only for this test.
set -eu
umask 077
dir=$(mktemp -d)
secure=
plain=
cleanup() {
  if [ -n "$secure" ]; then docker rm -f "$secure" >/dev/null; fi
  if [ -n "$plain" ]; then docker rm -f "$plain" >/dev/null; fi
  rm -rf "$dir"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=Test CA' \
  -addext 'basicConstraints=critical,CA:TRUE' -keyout "$dir/ca.key" -out "$dir/ca.crt" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj '/CN=localhost' -keyout "$dir/server.key" -out "$dir/server.csr" 2>/dev/null
printf 'subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n' > "$dir/extensions"
openssl x509 -req -days 1 -in "$dir/server.csr" -CA "$dir/ca.crt" -CAkey "$dir/ca.key" \
  -CAcreateserial -extfile "$dir/extensions" -out "$dir/server.crt"
export POSTGRES_PASSWORD
POSTGRES_PASSWORD=$(openssl rand -hex 24)
start() {
  docker run --rm -d -p 127.0.0.1::5432 --tmpfs /var/lib/postgresql/data -e POSTGRES_PASSWORD postgres:17-alpine "$@"
}
secure=$(start sh -ec '
  until test -f /tmp/ready; do sleep 0.1; done
  chown postgres:postgres /tmp/server.key /tmp/server.crt
  chmod 600 /tmp/server.key
  exec docker-entrypoint.sh postgres -c ssl=on -c ssl_cert_file=/tmp/server.crt -c ssl_key_file=/tmp/server.key')
docker cp "$dir/server.crt" "$secure:/tmp/server.crt"
docker cp "$dir/server.key" "$secure:/tmp/server.key"
docker exec "$secure" touch /tmp/ready
plain=$(start postgres -c ssl=off)
for id in "$secure" "$plain"; do
  n=0
  until docker exec "$id" pg_isready -q -h 127.0.0.1 -U postgres; do
    n=$((n + 1))
    if [ "$n" -ge 60 ]; then echo "PostgreSQL did not start" >&2; exit 1; fi
    sleep 0.5
  done
done
port() { docker port "$1" 5432/tcp | cut -d: -f2; }
export TLS_TEST_URL="postgresql://postgres:$POSTGRES_PASSWORD@localhost:$(port "$secure")/postgres"
export PLAIN_TEST_URL="postgres://postgres:$POSTGRES_PASSWORD@127.0.0.1:$(port "$plain")/postgres"
export TLS_TEST_CA="$dir/ca.crt"
cargo test --locked -p wiki-pp-server --test postgres_tls -- --ignored
