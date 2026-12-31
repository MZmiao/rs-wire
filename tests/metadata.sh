#!/bin/sh
# 使用真实 Go 工具链，记录 go list 调用以验证命中和失效。
set -eu
bin=$PWD/target/debug/rs-wire
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R tests/cross/. "$work/app"
cd "$work/app"
export GOOS=darwin GOARCH=arm64 GOFLAGS= GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB RS_WIRE_CACHE_DIR="$work/cache" RS_WIRE_CACHE_STATS=1
go mod init example.org/shared
go mod edit -go=1.22
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
export REAL_GO=$(command -v go) LIST_LOG="$work/list"
mkdir "$work/bin"
cat > "$work/bin/go" <<'GO'
#!/bin/sh
if [ "$1" = list ]; then echo "$@" >> "$LIST_LOG"; fi
exec "$REAL_GO" "$@"
GO
chmod +x "$work/bin/go"
export PATH="$work/bin:$PATH"
check() {
    : > "$LIST_LOG"
    "$bin" 2>log || { cat log; exit 1; }
    cat log
    if [ "$1" = hit ]; then test ! -s "$LIST_LOG"; else test -s "$LIST_LOG"; fi
}
check miss
cp wire_gen.go expected
check hit
rm wire_gen.go
check hit
cmp expected wire_gen.go
printf '\n// 变更模块配置\n' >>go.mod
check miss
check hit
printf '\n' >>go.sum
check miss
(export GOOS=linux GOARCH=amd64; check miss; check hit)
check miss
(export GOFLAGS=-mod=readonly; check miss; check hit)
check miss
cp first/client.go original
sed 's/New/Alt/g;s/AltSet/NewSet/g' original > first/client.go
check hit
rg -q 'hits=4 misses=1' log
rg -q 'client.Alt\(' wire_gen.go
cp original first/client.go
check hit
cmp expected wire_gen.go
cp wire.go base
sed '/^import (/a\
    _ "fmt"
' base >wire.go
check miss
rg -q '_ "fmt"' wire_gen.go
cp base wire.go
check miss
printf '//go:build linux\n\npackage app\nvar service int\n' >extra.go
check miss
cmp expected wire_gen.go
sed 's/linux/darwin/' extra.go >tmp && mv tmp extra.go
check miss
rg -q 'service2 "example.org/shared/service"' wire_gen.go
rm extra.go
check miss
printf 'package app\nvar service int\n' >extra.go
check miss
rg -q 'service2 "example.org/shared/service"' wire_gen.go
rm extra.go
check miss
cmp expected wire_gen.go
# 新导入导致 go list 失败，保留原输出。
printf 'package app\nimport _ "example.invalid/no-such-package"\n' >extra.go
if GOPROXY=off "$bin" 2>log; then exit 1; fi
cmp expected wire_gen.go
rm extra.go
mkdir ../one ../two
for dir in ../one ../two; do
    printf 'module example.org/lib\n\ngo 1.22\n' > "$dir/go.mod"
    printf 'package lib\ntype Message string\nfunc New() Message {return "ok"}\n' > "$dir/lib.go"
done
sed 's/package lib/package replacement/' ../one/lib.go >../two/lib.go
go mod edit -require=example.org/lib@v0.0.0 -replace=example.org/lib=../one
cat > more.go <<'GO'
//go:build wireinject

package app
import (
 dep "example.org/lib"
 "github.com/google/wire"
)
func initMessage() dep.Message {panic(wire.Build(dep.New))}
GO
check miss
check hit
rg -q 'lib.New\(' wire_gen.go
go mod edit -replace=example.org/lib=../two
check miss
rg -q 'replacement.New\(' wire_gen.go
printf '\n' >>../two/go.mod
check miss
printf 'go 1.22\nuse ./app\n' > ../go.work
export GOWORK="$work/go.work"
check miss
check hit
printf '\n' >>../go.work
check miss
check hit
(export RS_WIRE_CACHE_DIR=off; check miss)
(export RS_WIRE_L2=off; check miss; rg -q 'misses=0' log)
# 重建同长度、同修改时间的导入路径，旧包图不能继续使用。
cp -p more.go prev
sed 's/example.org\/lib/example.org\/bad/' prev >more.go
touch -r prev more.go
if GOPROXY=off "$bin" 2>log; then exit 1; fi
cp prev more.go
check hit
printf 'module example.org/shared/first\n\ngo 1.22\n' >first/go.mod
if GOPROXY=off "$bin" 2>log; then exit 1; fi
rm first/go.mod
check hit
# 完整缓存文件损坏后，下一次恢复到可命中状态。
find "$RS_WIRE_CACHE_DIR" -name 'graph-*.json' -exec sh -c 'for f do printf "broken" > "$f"; done' sh {} +
check miss
check hit
