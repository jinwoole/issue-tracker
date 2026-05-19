#!/bin/sh
set -eu

STATE_DIR="${ISSUE_TRACKER_STATE_DIR:-/data}"
WORKSPACE="${ISSUE_TRACKER_WORKSPACE:-default-workspace}"
PROJECT="${ISSUE_TRACKER_PROJECT:-CORE}"

if [ "$#" -eq 0 ] || [ "$1" = "serve" ]; then
  mkdir -p "$STATE_DIR"
  if [ ! -f "$STATE_DIR/issue-tracker.sqlite3" ] && [ ! -f "$STATE_DIR/config.toml" ]; then
    issue-tracker --state-dir "$STATE_DIR" init --name "$WORKSPACE" --project "$PROJECT"
  else
    issue-tracker --state-dir "$STATE_DIR" db migrate
  fi
  shift || true
  exec issue-tracker --state-dir "$STATE_DIR" serve --addr 0.0.0.0:8787 --require-token "$@"
fi

exec issue-tracker --state-dir "$STATE_DIR" "$@"
