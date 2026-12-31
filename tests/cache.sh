#!/bin/sh
# 验证冷启动、局部失效、输出恢复和缓存不可用时的生成行为。
set -eu
bin=$PWD/target/debug/rs-wire
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R tests/cross/. "$work/"
cd "$work"
export RS_WIRE_L3=off GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB RS_WIRE_CACHE_DIR="$work/cache" RS_WIRE_CACHE_STATS=1
go mod init example.org/shared
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
run() {
    "$bin" "$@" 2>log || { cat log; exit 1; }
    cat log
}
run
rg -q 'hits=0 misses=5' log
cp wire_gen.go expected
touch -t 200001010000 wire_gen.go
run
rg -q 'hits=5 misses=0' log
test expected -nt wire_gen.go
cmp expected wire_gen.go
printf '//go:build !wireinject\n\npackage app\n' >wire_gen.go
run
cmp expected wire_gen.go
rm wire_gen.go
run
cmp expected wire_gen.go
printf '// 自定义文件头\n' >header
run -header_file header
rg -q '自定义文件头' wire_gen.go
run
cmp expected wire_gen.go
# 相同长度、恢复原时间戳的改名也必须被识别。
cp -p first/client.go original
sed 's/New/Alt/g;s/AltSet/NewSet/g' original >first/client.go
touch -r original first/client.go
run
rg -q 'hits=4 misses=1' log
rg -q 'client.Alt\(' wire_gen.go
go test -p=2 -count=1 .
cp original first/client.go
run
cmp expected wire_gen.go
# 新文件引入包级同名变量，导致生成的导入别名变化。
printf 'package app\nvar service int\n' > extra.go
run
rg -q 'service2 "example.org/shared/service"' wire_gen.go
rm extra.go
run
cmp expected wire_gen.go
export GOOS=darwin
printf '//go:build linux\n\npackage app\nvar service int\n' > tagged.go
(export GOOS=linux; run)
rg -q 'service2 "example.org/shared/service"' wire_gen.go
run
unset GOOS
rm tagged.go
cmp expected wire_gen.go
# 包声明变化，导入方的隐式别名也要重新解析。
sed 's/package client/package otherclient/' original >first/client.go
if "$bin" 2>log; then exit 1; fi
cmp expected wire_gen.go
cp original first/client.go
find "$RS_WIRE_CACHE_DIR" -type f -exec sh -c 'for f do printf "broken" > "$f"; done' sh {} +
run
rg -q 'hits=0 misses=5' log
cmp expected wire_gen.go
(export RS_WIRE_CACHE_DIR="$work/original"; run)
cmp expected wire_gen.go
(export RS_WIRE_CACHE_DIR=off; run)
cmp expected wire_gen.go
