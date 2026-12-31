#!/bin/sh
# 通过 Go 的包模式选择多个生成目标，检查去重、空匹配、错误退出及缓存恢复。
set -eu
bin=${1:-target/debug/rs-wire}
case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GOMAXPROCS=2 GOMEMLIMIT=2560MiB GOWORK=off RS_WIRE_CACHE_DIR="$work/cache" RS_WIRE_CACHE_STATS=1
mkdir -p "$work/cmd/app" "$work/internal/nested" "$work/pkg/plain" "$work/pkg/set" "$work/other"
for pkg in cmd/app internal/nested other; do cp tests/shared/*.go "$work/$pkg/"; done
cd "$work"
go mod init example.org/multi
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
printf 'package plain\n' >pkg/plain/plain.go
printf 'package set\nimport "github.com/google/wire"\nvar Set = wire.NewSet()\n' >pkg/set/set.go
"$bin" ./cmd/... ./internal/... ./pkg/... ./cmd/app 2>log || { cat log; exit 1; }
cat log
test -f cmd/app/wire_gen.go
test -f internal/nested/wire_gen.go
test ! -e other/wire_gen.go
test ! -e pkg/plain/wire_gen.go
test ! -e pkg/set/wire_gen.go
test "$(rg -c 'wrote .*wire_gen.go' log)" = 2
cmp cmd/app/wire_gen.go internal/nested/wire_gen.go
cp cmd/app/wire_gen.go expected
rm cmd/app/wire_gen.go internal/nested/wire_gen.go
"$bin" example.org/multi/cmd/app ./internal/nested 2>log
cmp expected cmd/app/wire_gen.go
cmp expected internal/nested/wire_gen.go
if [ "$#" = 0 ]; then test "$(rg -c 'result hit' log)" = 2; fi
mkdir empty
"$bin" ./empty/...
if "$bin" ./absent/... 2>log; then exit 1; fi
if "$bin" ./missing ./cmd/app 2>log; then exit 1; fi
printf '// 测试文件头\n' >header
"$bin" gen -header_file header ./cmd/... ./internal/...
for pkg in cmd/app internal/nested; do rg -q '测试文件头' "$pkg/wire_gen.go"; done
go test -p=2 -count=1 ./cmd/... ./internal/... ./pkg/...
cp cmd/app/wire_gen.go before
sed 's/newClient, //' cmd/app/wire.go >tmp && mv tmp cmd/app/wire.go
rm internal/nested/wire_gen.go
if "$bin" ./cmd/... ./internal/... 2>log; then exit 1; fi
rg -q 'cmd/app' log
cmp before cmd/app/wire_gen.go
cmp expected internal/nested/wire_gen.go
