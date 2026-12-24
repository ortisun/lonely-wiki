#!/bin/sh
# Prints the address of the PostgreSQL that the tests of the Rust server use, and nothing else,
# so that a command reads it: TEST_DATABASE_URL="$(tools/test-db.sh)" cargo test --workspace
#
# When TEST_DATABASE_URL is set, that is the address. When it is not, this starts a container
# named lonely-wiki-test-db on 127.0.0.1:54330, with its data in memory, and waits for it to
# answer. The container is reached only from this machine and holds only what the tests make,
# so it asks for no password. `tools/test-db.sh --stop` removes it.
set -eu

NAME=lonely-wiki-test-db
PORT=54330
IMAGE=postgres:17-alpine

if [ "${1:-}" = "--stop" ]; then
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  exit 0
fi

if [ -n "${TEST_DATABASE_URL:-}" ]; then
  echo "$TEST_DATABASE_URL"
  exit 0
fi

if ! command -v docker >/dev/null 2>&1; then
  echo "TEST_DATABASE_URL is not set and Docker is not installed. Set it to the address of a PostgreSQL whose user may create databases." >&2
  exit 1
fi

if [ -z "$(docker ps --quiet --filter "name=^${NAME}$")" ]; then
  # A container of this name that stopped is one of an earlier run: its data was in memory.
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  docker run --detach --name "$NAME" --publish "127.0.0.1:${PORT}:5432" --tmpfs /var/lib/postgresql/data \
    --env POSTGRES_HOST_AUTH_METHOD=trust "$IMAGE" \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c max_connections=300 >/dev/null
fi

# The server of the first start listens only inside the container, so this waits for the real one.
tries=0
until docker exec "$NAME" pg_isready --quiet --host 127.0.0.1 --username postgres >/dev/null 2>&1; do
  tries=$((tries + 1))
  if [ "$tries" -gt 150 ]; then
    echo "The container $NAME did not answer in 30 seconds. See: docker logs $NAME" >&2
    exit 1
  fi
  sleep 0.2
done

echo "postgres://postgres@127.0.0.1:${PORT}/postgres"
