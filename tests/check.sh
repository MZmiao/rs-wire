#!/bin/sh
set -eu
bin=${1:-target/debug/rs-wire}
case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R "$(dirname "$0")/${2:-shared}/." "$work/"
cd "$work"
export GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB
go mod init example.org/shared
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
"$bin"
go test -p=2 -count=1 -v .
