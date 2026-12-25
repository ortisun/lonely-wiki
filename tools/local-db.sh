#!/bin/sh
# The PostgreSQL of a wiki on one machine, which the Rust server needs where the Node server
# kept a database inside itself. It starts the database when it is not running, and runs a
# command with DATABASE_URL set for that command alone:
#
#   tools/local-db.sh example target/release/lonely-wiki --example --sign-in   (pnpm example:rust)
#   tools/local-db.sh wiki target/release/lonely-wiki                          (pnpm start:rust)
#   tools/local-db.sh example            starts the database and says where it is
#   tools/local-db.sh example --stop     stops it. Its data stay, and the next start finds them
#   tools/local-db.sh example --forget   removes it with its data, for an example that starts again
#   tools/local-db.sh wiki --forget lonely-wiki-db   the same for your own wiki, which is the loss
#                                        of its documents: it is done only when the name is said
#
# Each of the two is a container of its own, with a volume of its own, reached only from this
# machine:
#
#   example   lonely-wiki-example-db   127.0.0.1:54331   the wiki of `pnpm example`
#   wiki      lonely-wiki-db           127.0.0.1:54332   your own wiki, of `pnpm start`
#
# The example never gets another database than its own: this script does not read DATABASE_URL
# for it, so the address of a real wiki that is still in a shell is not used. Without Docker,
# name a database for the example alone in EXAMPLE_DATABASE_URL. Your own wiki uses
# DATABASE_URL when it is set, and then no container is started.
#
# LOCAL_DB_NAME names another container and volume, and LOCAL_DB_PORT another port, for a
# second wiki on the same machine, such as the one of another checkout.
#
# The password is made by chance at the first start and is never printed. It is kept by Docker
# with the container, and is read from there each time, so every checkout of this repository
# reaches the same database. A container that was removed is made again over its volume, with
# a new password.
#
# The names of this file are in small letters: a name in capitals that the shell exports, such
# as PORT, would reach the command changed.
set -eu

case "${1:-}" in
  example) db_name=lonely-wiki-example-db; db_port=54331; db_own=${EXAMPLE_DATABASE_URL:-}; db_variable=EXAMPLE_DATABASE_URL; db_what="the example" ;;
  wiki) db_name=lonely-wiki-db; db_port=54332; db_own=${DATABASE_URL:-}; db_variable=DATABASE_URL; db_what="your wiki" ;;
  *)
    echo "Say which database: tools/local-db.sh example, or tools/local-db.sh wiki. The top of the file says what follows." >&2
    exit 2
    ;;
esac
shift
db_name=${LOCAL_DB_NAME:-$db_name}
db_port=${LOCAL_DB_PORT:-$db_port}
db_image=postgres:18
db_made=

without_docker() {
  if [ "$db_variable" = EXAMPLE_DATABASE_URL ]; then
    echo "$1 Install Docker, or set EXAMPLE_DATABASE_URL to the address of a PostgreSQL database that holds nothing but the example." >&2
  else
    echo "$1 Install Docker, or set DATABASE_URL to the address of a PostgreSQL that you already have." >&2
  fi
  exit 1
}

case "${1:-}" in
  --stop)
    docker stop "$db_name" >/dev/null 2>&1 || true
    exit 0
    ;;
  --forget)
    if [ "$db_variable" = DATABASE_URL ] && [ "${2:-}" != "$db_name" ]; then
      echo "This removes the database of your wiki, with every document in it. To do it, say its name: tools/local-db.sh wiki --forget $db_name" >&2
      exit 1
    fi
    docker rm -f "$db_name" >/dev/null 2>&1 || true
    docker volume rm "$db_name" >/dev/null 2>&1 || true
    exit 0
    ;;
esac

if [ -n "$db_own" ]; then
  [ "$#" -gt 0 ] || { echo "The database of $db_what is the one that $db_variable names." >&2; exit 0; }
  export DATABASE_URL="$db_own"
  exec "$@"
fi

command -v docker >/dev/null 2>&1 || without_docker "The wiki keeps its documents in PostgreSQL, and Docker is not installed to start one."
docker info >/dev/null 2>&1 || without_docker "The wiki keeps its documents in PostgreSQL, and Docker does not answer: start it."

if [ -z "$(docker ps --quiet --filter "name=^${db_name}$")" ]; then
  if [ -n "$(docker ps --all --quiet --filter "name=^${db_name}$")" ]; then
    # It was stopped, by `--stop` or with the machine.
    docker start "$db_name" >/dev/null
  else
    # The password reaches Docker through the environment, not as an argument that `ps` shows.
    POSTGRES_PASSWORD=$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')
    export POSTGRES_PASSWORD
    docker run --detach --name "$db_name" --publish "127.0.0.1:${db_port}:5432" \
      --volume "$db_name:/var/lib/postgresql" --env POSTGRES_USER=wiki --env POSTGRES_DB=wiki --env POSTGRES_PASSWORD \
      "$db_image" >/dev/null
    unset POSTGRES_PASSWORD
    db_made=yes
  fi
fi

# The server of the first start listens only inside the container, so this waits for the real one.
db_tries=0
until docker exec "$db_name" pg_isready --quiet --host 127.0.0.1 --username wiki --dbname wiki >/dev/null 2>&1; do
  db_tries=$((db_tries + 1))
  if [ "$db_tries" -gt 300 ]; then
    echo "The container $db_name did not answer in 60 seconds. See: docker logs $db_name" >&2
    exit 1
  fi
  sleep 0.2
done

if [ -n "$db_made" ]; then
  # A volume that an earlier container filled keeps the password of that one. The container
  # itself gives the role the new one, where no password is asked: inside it.
  docker exec "$db_name" sh -c 'psql --quiet --username wiki --dbname wiki --command "alter role wiki password '"'"'$POSTGRES_PASSWORD'"'"'"' >/dev/null
fi

if [ "$#" -eq 0 ]; then
  echo "The database of $db_what is the container $db_name, on 127.0.0.1:$db_port." >&2
  exit 0
fi

db_password=$(docker inspect "$db_name" --format '{{range .Config.Env}}{{println .}}{{end}}' | sed -n 's/^POSTGRES_PASSWORD=//p')
export DATABASE_URL="postgres://wiki:${db_password}@127.0.0.1:${db_port}/wiki"
exec "$@"
