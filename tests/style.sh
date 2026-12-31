#!/bin/sh
set -eu
bin=$PWD/target/debug/rs-wire
fixtures=$PWD/tests
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB
cd "$work"
go mod init example.org/shared
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
for fixture in shared cross bind composite struct style; do
 mkdir "$fixture"
 cp -R "$fixtures/$fixture/." "$fixture/"
 cp go.mod go.sum "$fixture/"
 (
  cd "$fixture"
  wire
  mv wire_gen.go expected
  "$bin"
  diff -u expected wire_gen.go
 )
done
