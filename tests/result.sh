#!/bin/sh
# 真实运行 gofmt 并记录调用，验证命中时确实跳过格式化。
set -eu
bin=$PWD/target/debug/rs-wire
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp -R tests/cross/. "$work/app"
cd "$work/app"
export GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB RS_WIRE_CACHE_DIR="$work/cache" RS_WIRE_CACHE_STATS=1
export REAL_FMT=$(command -v gofmt) FMT_LOG="$work/fmt"
mkdir "$work/bin"
cat > "$work/bin/gofmt" <<'FMT'
#!/bin/sh
echo called >> "$FMT_LOG"
if [ -n "$FAIL_FORMAT" ]; then cat >/dev/null; exit 1; fi
exec "$REAL_FMT" "$@"
FMT
chmod +x "$work/bin/gofmt"
export PATH="$work/bin:$PATH"
go mod init example.org/shared
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
check() {
    state=$1; shift
    : > "$FMT_LOG"
    "$bin" "$@" 2>log || { cat log; exit 1; }
    cat log
    if [ "$state" = hit ]; then
        test ! -s "$FMT_LOG"
        rg -q 'result hit' log
    else
        test -s "$FMT_LOG"
    fi
}
check miss
cp wire_gen.go expected
touch -t 200001010000 wire_gen.go
check hit
test expected -nt wire_gen.go
rm wire_gen.go
check hit
cmp expected wire_gen.go
printf '// 修改\n' >>wire_gen.go
check hit
cmp expected wire_gen.go
# 只改函数与集合里的构造函数名，不触发 L2 重建。
cp -p first/client.go original
sed 's/New/Alt/g;s/AltSet/NewSet/g' original >first/client.go
touch -r original first/client.go
check miss
rg -q 'metadata hit' log
rg -q 'client.Alt\(' wire_gen.go
check hit
go test -p=2 -count=1 .
cp wire_gen.go good
sed 's/func Alt/func Bad/' first/client.go >tmp && mv tmp first/client.go
if "$bin" 2>log; then exit 1; fi
cmp good wire_gen.go
cp original first/client.go
if FAIL_FORMAT=1 "$bin" 2>log; then exit 1; fi
cmp good wire_gen.go
check miss
cmp expected wire_gen.go
printf '// 头一\n' > header
check miss -header_file header
check hit -header_file header
printf '// 头二\n' > header
check miss -header_file header
rg -q '头二' wire_gen.go
check miss
cmp expected wire_gen.go
printf '\n' >>go.mod
check miss
check hit
printf 'package app\nvar service int\n' >extra.go
check miss
rg -q 'service2 "example.org/shared/service"' wire_gen.go
rm extra.go
check miss
cmp expected wire_gen.go
printf '\n# 新版格式化工具\n' >> "$work/bin/gofmt"
check miss
check hit
find "$RS_WIRE_CACHE_DIR" -name 'result-*' -type f -exec sh -c 'for f do printf "broken" > "$f"; done' sh {} +
check miss
cmp expected wire_gen.go
check hit
(export RS_WIRE_L3=off; check miss; rg -q 'metadata hit' log)
(export RS_WIRE_L2=off; check miss)
(export RS_WIRE_CACHE_DIR=off; check miss)
# 删除注入器后不能恢复旧文件。
rm wire.go wire_gen.go
printf 'package app\n' >empty.go
"$bin"
test ! -e wire_gen.go
