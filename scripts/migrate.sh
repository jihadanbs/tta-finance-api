#!/usr/bin/env bash
set -euo pipefail

# Load .env if it exists
if [ -f .env ]; then
  set -a
  source .env
  set +a
fi

CMD="${1:-help}"
ARG="${2:-}"

case "$CMD" in
generate)
    if [ -z "$ARG" ]; then
      echo "Usage: ./scripts/migrate.sh generate <migration_name>"
      exit 1
    fi
    sqlx migrate add -r "$ARG"
    ;;
  up)
    sqlx migrate run
    ;;
  down)
    sqlx migrate revert
    ;;
  status)
    sqlx migrate info
    ;;
  *)
    echo "Available commands:"
    echo "  ./scripts/migrate.sh generate <migration_name>  -> create new up.sql & down.sql migration files"
    echo "  ./scripts/migrate.sh up                        -> run all pending migrations"
    echo "  ./scripts/migrate.sh down                      -> rollback the latest migration"
    echo "  ./scripts/migrate.sh status                    -> check migration status in the database"
    exit 1
    ;;
esac
