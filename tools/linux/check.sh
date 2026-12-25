#!/bin/bash
# Runs the checks of the wiki on Linux, in a container, beside a PostgreSQL 17 of its own:
#
#   tools/linux/check.sh                      pnpm install --frozen-lockfile && pnpm check
#   tools/linux/check.sh cargo test -p lonely-wiki-server --test mirror
#   LINUX_PLATFORM=linux/amd64 tools/linux/check.sh cargo test --workspace
#   tools/linux/check.sh --stop               removes the containers, the network, the volumes and the image
#
# The container gets a copy of this checkout as git sees it: the files that are in git and the
# new ones that .gitignore does not name, as they are now. So node_modules, target and data
# are not copied, and what a file needs and git does not have is missing, as on the runner of
# .github/workflows/check.yml, whose steps these are. The compiled crates and the packages of
# npm are kept in volumes between two runs.
#
# The container sees two processors and at most 3.5 GiB of memory, LINUX_CPUS and LINUX_MEMORY
# when they are set, and its PostgreSQL at most 1 GiB, LINUX_DATABASE_MEMORY. Without a limit,
# linking the forty test programs of the server on sixteen processors took all the memory that
# Docker had, and the system ended processes of other containers. With the limit it is this
# run that fails. On 2026-12-25 the whole check passed on arm64 with two processors and 3 GiB,
# nothing compiled before: the container reached 2.6 GiB, the files it held in memory counted,
# and never its limit, and the PostgreSQL 320 MiB, its data counted. The Rust checks alone
# passed on an imitated amd64 with four processors and 3.5 GiB.
#
# LINUX_PLATFORM names another processor than the one of this machine, which Docker then
# imitates, slowly. LINUX_PREFIX names the containers, the network, the volumes and the image,
# `lonely-wiki-linux` when absent. LONELY_CHART_BIN names a command line of lonely-chart built
# for that Linux, which four tests need and skip without.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PREFIX=${LINUX_PREFIX:-lonely-wiki-linux}
PLATFORM=${LINUX_PLATFORM:-}
CPUS=${LINUX_CPUS:-2}
MEMORY=${LINUX_MEMORY:-3500m}
DATABASE_MEMORY=${LINUX_DATABASE_MEMORY:-1g}
# One image and one set of volumes for each processor.
SUFFIX=$(printf %s "${PLATFORM:-native}" | tr -c 'a-z0-9' '-')
IMAGE="$PREFIX-check:$SUFFIX"
NETWORK="$PREFIX"
DATABASE="$PREFIX-db"

if ! command -v docker >/dev/null 2>&1; then
  echo "Docker is not installed. tools/linux/check.sh runs the checks in a container." >&2
  exit 1
fi

if [ "${1:-}" = "--stop" ]; then
  docker rm -f "$DATABASE" >/dev/null 2>&1 || true
  docker ps -aq --filter "name=^$PREFIX-check-" | xargs -r docker rm -f >/dev/null 2>&1 || true
  docker network rm "$NETWORK" >/dev/null 2>&1 || true
  docker volume ls -q --filter "name=^$PREFIX-" | xargs -r docker volume rm >/dev/null 2>&1 || true
  docker images -q "$PREFIX-check" | sort -u | xargs -r docker rmi -f >/dev/null 2>&1 || true
  exit 0
fi

docker build --quiet ${PLATFORM:+--platform "$PLATFORM"} --tag "$IMAGE" "$ROOT/tools/linux" >/dev/null
docker network inspect "$NETWORK" >/dev/null 2>&1 || docker network create "$NETWORK" >/dev/null

# The PostgreSQL of the tests: its data in memory, reached only from the network of this
# script, with no port of this machine. It holds only what the tests make, so it asks for no
# password, as the one of tools/test-db.sh.
if [ -z "$(docker ps --quiet --filter "name=^${DATABASE}$")" ]; then
  docker rm -f "$DATABASE" >/dev/null 2>&1 || true
  docker run --detach --name "$DATABASE" --network "$NETWORK" --tmpfs /var/lib/postgresql/data \
    --memory "$DATABASE_MEMORY" --memory-swap "$DATABASE_MEMORY" \
    --env POSTGRES_HOST_AUTH_METHOD=trust postgres:17-alpine \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c max_connections=300 >/dev/null
fi
tries=0
until docker exec "$DATABASE" pg_isready --quiet --host 127.0.0.1 --username postgres >/dev/null 2>&1; do
  tries=$((tries + 1))
  if [ "$tries" -gt 150 ]; then
    echo "The container $DATABASE did not answer in 30 seconds. See: docker logs $DATABASE" >&2
    exit 1
  fi
  sleep 0.2
done

if [ "$#" -eq 0 ]; then
  set -- sh -c 'pnpm install --frozen-lockfile && pnpm check'
fi

# The command line of lonely-chart, when one is named, is read from the container at one place.
STORIES=
if [ -n "${LONELY_CHART_BIN:-}" ]; then
  STORIES="--volume $LONELY_CHART_BIN:/usr/local/bin/lonely-chart:ro --env LONELY_CHART_BIN=/usr/local/bin/lonely-chart"
fi

cd "$ROOT"
# The checkout as git sees it, with the files that were deleted and not committed left out. It
# is unpacked by the person of the container, who then runs the command.
# shellcheck disable=SC2086 # STORIES is two options or none.
git ls-files --cached --others --exclude-standard -z \
  | while IFS= read -r -d '' file; do [ -e "$file" ] && printf '%s\0' "$file"; done \
  | COPYFILE_DISABLE=1 tar --no-xattrs --create --null --files-from - --file - \
  | docker run --rm --interactive --name "$PREFIX-check-$SUFFIX-$$" ${PLATFORM:+--platform "$PLATFORM"} --network "$NETWORK" \
      --cpuset-cpus "0-$((CPUS - 1))" --memory "$MEMORY" --memory-swap "$MEMORY" \
      --env TEST_DATABASE_URL="postgres://postgres@$DATABASE:5432/postgres" $STORIES \
      --volume "$PREFIX-target-$SUFFIX:/cache/target" --volume "$PREFIX-pnpm-$SUFFIX:/cache/pnpm" \
      --volume "$PREFIX-cargo-$SUFFIX:/usr/local/cargo/registry" \
      --env npm_config_store_dir=/cache/pnpm \
      "$IMAGE" sh -c 'tar --extract --file - --directory /work && exec "$@"' sh "$@"
