#!/bin/sh
set -eu
bin=$PWD/target/debug/rs-wire
fixtures=$PWD/tests
original=${WIRE_BIN:-$(command -v wire)}
if "$original" --version 2>/dev/null | rg -q '^rs-wire '; then
 echo '请设置 WIRE_BIN 指向原版 Google Wire' >&2
 exit 1
fi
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
  "$original"
  mv wire_gen.go expected
  "$bin"
  diff -u expected wire_gen.go
 )
done
