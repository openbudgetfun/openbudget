#!/usr/bin/env bash
# Start the same development and test databases as docker-compose.yaml.
set -euo pipefail

PG_BIN="/usr/lib/postgresql/16/bin"
if [ ! -x "$PG_BIN/initdb" ]; then
	echo "PostgreSQL 16 binaries not found at $PG_BIN. Run .cursor/install.sh first." >&2
	exit 1
fi
export PATH="$PG_BIN:$PATH"

STATE="${HOME}/.openbudget"
mkdir -p "$STATE"

start_postgres() {
	name="$1"
	port="$2"
	data="${STATE}/pg-${name}"

	if pg_isready -h 127.0.0.1 -p "$port" -q; then
		echo "postgres already accepting connections on ${port}"
		return 0
	fi

	if [ ! -f "${data}/PG_VERSION" ]; then
		rm -rf "$data"
		mkdir -p "$data"
		pwfile="$(mktemp)"
		printf '%s\n' 'changeme' >"$pwfile"
		initdb \
			-D "$data" \
			--username=postgres \
			--auth-local=trust \
			--auth-host=scram-sha-256 \
			--pwfile="$pwfile" \
			--no-instructions
		rm -f "$pwfile"
		cat >>"${data}/postgresql.conf" <<EOF
listen_addresses = '127.0.0.1'
port = ${port}
unix_socket_directories = '${data}'
EOF
	fi

	if [ -f "${data}/postmaster.pid" ]; then
		pid="$(head -n 1 "${data}/postmaster.pid" || true)"
		if [ -z "$pid" ] || ! kill -0 "$pid" 2>/dev/null; then
			rm -f "${data}/postmaster.pid"
		fi
	fi

	pg_ctl -D "$data" -l "${data}/server.log" -w start
	for _ in $(seq 1 30); do
		if pg_isready -h 127.0.0.1 -p "$port" -q; then
			return 0
		fi
		sleep 1
	done
	echo "postgres on port ${port} did not become ready" >&2
	cat "${data}/server.log" >&2 || true
	exit 1
}

ensure_database() {
	port="$1"
	name="$2"
	exists="$(PGPASSWORD=changeme psql -h 127.0.0.1 -p "$port" -U postgres -d postgres -tAc \
		"SELECT 1 FROM pg_database WHERE datname='${name}'")"
	if [ "$exists" != "1" ]; then
		PGPASSWORD=changeme psql -h 127.0.0.1 -p "$port" -U postgres -d postgres -c \
			"CREATE DATABASE \"${name}\" OWNER postgres"
	fi
}

start_postgres test 9090
ensure_database 9090 openbudget_test
start_postgres dev 8090
ensure_database 8090 openbudget
ensure_database 8090 openbudget_test

echo "OpenBudget PostgreSQL databases are ready on 8090 and 9090."
