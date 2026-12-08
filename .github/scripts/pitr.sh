#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# ops.pitr: a backup and the server's log, restored into new servers, in disposable containers named
# persistant-test-pitr-*. PostgreSQL: base backup + archived WAL. MariaDB and MySQL: dump + binary log. Each run
# restores twice, to the instant and (the known-bad control) to the end. Writes the matrix file to $3.
#   bash .github/scripts/pitr.sh <postgres|mariadb|mysql> <image> <out.tsv>
set -euo pipefail
export MSYS_NO_PATHCONV=1
engine=$1
image=$2
out=$3
p=persistant-test-pitr
port=${PITR_PORT:-55490}
work=$(mktemp -d)
# The probe is a native program: on Windows it needs the drive form of the path.
state=$(cygpath -m "$work" 2>/dev/null || echo "$work")/state

cleanup() {
  docker rm -fv $p-src $p-target $p-control >/dev/null 2>&1 || true
  docker volume rm -f $p-archive $p-backup >/dev/null 2>&1 || true
  rm -rf "$work"
}
cleanup
mkdir -p "$work"
trap cleanup EXIT

probe() { # probe <port> <args...>
  local at=$1 url
  shift
  if [ "$engine" = postgres ]; then
    url="postgres://postgres:persistant-test@127.0.0.1:$at/persistant?sslmode=disable"
  elif [ "$engine" = mariadb ]; then
    url="mysql://root:persistant-test@127.0.0.1:$at/persistant?ssl-mode=DISABLED"
  else
    url="mysql://root:persistant-test@127.0.0.1:$at/persistant?ssl-mode=REQUIRED"
  fi
  PERSISTANT_TEST_DATABASE_URL=$url \
    cargo run --locked -q -p persistant-sqlx --features mysql --example pitr_probe -- "$@"
}

wait_for() { # wait_for <container> <sql that prints t when ready>
  for _ in $(seq 1 90); do
    if [ "$(docker exec -e PGPASSWORD=persistant-test "$1" psql -h 127.0.0.1 -U postgres -d persistant -tAc "$2" 2>/dev/null)" = t ]; then
      return 0
    fi
    sleep 1
  done
  echo "timed out waiting for $1" >&2
  docker logs "$1" >&2
  return 1
}

postgres_restores() {
docker run -d --name $p-src -p 127.0.0.1:$port:5432 -v $p-archive:/archive -v $p-backup:/backup \
  -e POSTGRES_PASSWORD=persistant-test -e POSTGRES_DB=persistant "$image" \
  -c archive_mode=on -c "archive_command=cp %p /archive/%f" >/dev/null
wait_for $p-src "select true"
docker exec $p-src chown postgres /archive /backup
docker exec -u postgres $p-src pg_basebackup -D /backup/base -X stream -c fast

instant=$(probe $port write "$state")

# Close the current WAL segment and wait until the archive holds it.
segment=$(docker exec $p-src psql -U postgres -d persistant -tAc "select pg_walfile_name(pg_switch_wal())")
wait_for $p-src "select coalesce(last_archived_wal >= '$segment', false) from pg_stat_archiver"
docker stop $p-src >/dev/null

restore() { # restore <name> <port> <extra postgres settings...>
  local name=$1 at=$2
  shift 2
  docker run -d --name "$name" -p 127.0.0.1:$at:5432 -v $p-archive:/archive:ro -v $p-backup:/backup:ro \
    --user postgres --entrypoint bash "$image" -c \
    'cp -a /backup/base /tmp/data && chmod 700 /tmp/data && touch /tmp/data/recovery.signal && exec postgres -D /tmp/data -c listen_addresses="*" -c "restore_command=cp /archive/%f %p" "$@"' \
    restore "$@" >/dev/null
  wait_for "$name" "select not pg_is_in_recovery()"
}

restore $p-target $((port + 1)) -c "recovery_target_time=$instant" -c recovery_target_action=promote
restore $p-control $((port + 2))
}

# MariaDB and MySQL differ only in the programs' names and one dump option.
if [ "$engine" = mysql ]; then
  client=mysql dumper=mysqldump replayer=mysqlbinlog position=--source-data=2
else
  client=mariadb dumper=mariadb-dump replayer=mariadb-binlog position=--master-data=2
fi

sql() { docker exec -i "$1" $client -uroot -ppersistant-test "${@:2}"; }

# `mysql:8.4` ships no mysqlbinlog. Take it from MySQL's own client package of the image's version:
# the file is pinned by SHA-256 and its signature checked with the key the image already trusts.
# --nodeps/--replacefiles: the package overlaps the image's minimal server package.
add_mysqlbinlog() {
  docker exec "$1" bash -c 'set -euo pipefail
    curl -fsSLo /tmp/client.rpm https://repo.mysql.com/yum/mysql-8.4-community/el/9/x86_64/mysql-community-client-8.4.11-1.el9.x86_64.rpm
    echo "2f1e8317c557363dd1554b29a9f6d69403802dc623fe72d9995f20f542771bb1  /tmp/client.rpm" | sha256sum -c -
    rpm --import /etc/pki/rpm-gpg/RPM-GPG-KEY-mysql
    rpm -K /tmp/client.rpm
    rpm -i --nodeps --replacefiles /tmp/client.rpm
    mysqlbinlog --version'
}

server_up() { # server_up <name> <port> <server settings...>
  local name=$1 at=$2
  shift 2
  docker run -d --name "$name" -p 127.0.0.1:$at:3306 -v $p-archive:/archive \
    -e MARIADB_ROOT_PASSWORD=persistant-test -e MARIADB_DATABASE=persistant \
    -e MYSQL_ROOT_PASSWORD=persistant-test -e MYSQL_DATABASE=persistant "$image" "$@" >/dev/null
  # TCP only answers once the image's initialisation server is gone.
  for _ in $(seq 1 90); do
    sql "$name" -h 127.0.0.1 -e "select 1" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "timed out waiting for $name" >&2
  docker logs "$name" >&2
  return 1
}

binlog_restores() {
  server_up $p-src $port --log-bin=/var/lib/mysql/binlog --binlog-format=ROW
  # The dump records the log position it was taken at; recovery replays the log from there.
  docker exec $p-src $dumper -uroot -ppersistant-test --single-transaction $position \
    --databases persistant >"$work/dump.sql"
  local from file pos
  from=$(grep -m1 -E 'CHANGE (MASTER|REPLICATION SOURCE) TO' "$work/dump.sql")
  file=$(sed "s/.*_LOG_FILE='\([^']*\)'.*/\1/" <<<"$from")
  pos=$(sed 's/.*_LOG_POS=\([0-9]*\).*/\1/' <<<"$from")

  instant=$(probe $port write "$state")
  sql $p-src -e "flush binary logs"
  docker exec $p-src bash -c "cp /var/lib/mysql/binlog.[0-9][0-9][0-9][0-9][0-9][0-9] /archive/"
  docker stop $p-src >/dev/null

  restore() { # restore <name> <port> <extra mariadb-binlog options...>
    local name=$1 at=$2
    shift 2
    server_up "$name" "$at"
    if [ "$engine" = mysql ]; then add_mysqlbinlog "$name" >&2; fi
    sql "$name" <"$work/dump.sql"
    docker exec "$name" bash -c \
      'set -o pipefail; replayer=$1; client=$2; from=$3; pos=$4; shift 4; cd /archive; $replayer --start-position="$pos" "$@" $(ls binlog.* | sed -n "/^$from\$/,\$p") | $client -uroot -ppersistant-test' \
      replay $replayer $client "$file" "$pos" "$@"
  }
  restore $p-target $((port + 1)) "--stop-datetime=$instant"
  restore $p-control $((port + 2))
}

case $engine in
  postgres) postgres_restores ;;
  mariadb | mysql) binlog_restores ;;
  *) echo "unknown engine: $engine" >&2; exit 2 ;;
esac

at_target=$(probe $((port + 1)) read "$state")
control=$(probe $((port + 2)) read "$state")
echo "instant $instant: restored to it reads '$at_target', restored to the end reads '$control'" >&2
probe $((port + 1)) row "$at_target" "$control" >"$out"
cat "$out" >&2
