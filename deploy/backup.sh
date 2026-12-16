#!/bin/bash
# The copies of the database, in /backups.
#   backup.sh                 one copy a day, for ever
#   backup.sh once            one copy now
#   backup.sh restore <file>  put a copy back, over what the database has. Stop the wiki first
set -uo pipefail
umask 077

copy() {
  local file
  # A wiki without documents has nothing to lose, and its copy would push a good one out.
  if [ "$(psql -tAc "select count(*) from revisions" 2>/dev/null || echo 0)" = 0 ]; then
    echo "The wiki has no documents, so there is nothing to copy."
    return
  fi
  file="/backups/wiki-$(date -u +%Y-%m-%dT%H%M%SZ).dump"
  # The name is only given to a copy that ended well, so a half one is never restored.
  if pg_dump --format=custom --file="$file.partial" && mv "$file.partial" "$file"; then
    echo "Wrote $file"
    ls -1t /backups/wiki-*.dump | tail -n "+$((KEEP + 1))" | xargs -r rm --
  else
    rm -f "$file.partial"
    echo "The copy failed. The ones before it stay." >&2
    return 1
  fi
}

case "${1:-}" in
  once) copy ;;
  restore)
    file="/backups/$(basename "${2:?Name a file of deploy/backups}")"
    # All or nothing: a copy that does not fit leaves the database as it was.
    pg_restore --clean --if-exists --single-transaction --exit-on-error --dbname="$PGDATABASE" "$file" && echo "Restored $file"
    ;;
  *)
    trap exit TERM
    while true; do
      # Looking each hour, a server that restarts makes no second copy and misses no day.
      [ -n "$(find /backups -name 'wiki-*.dump' -mmin -1430)" ] || copy
      sleep 3600 & wait $!
    done
    ;;
esac
