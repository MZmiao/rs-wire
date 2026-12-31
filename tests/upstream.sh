#!/bin/sh
# 使用官方模块中的测试数据，源码和生成结果只放在临时目录。
set -eu
bin=$PWD/target/debug/rs-wire
export GOMAXPROCS=2 GOMEMLIMIT=2560MiB GOWORK=off
wire=$(go env GOMODCACHE)/github.com/google/wire@v0.7.0
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
go mod init example.com
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
passed=0
failed=0
check() (
    set -e
    name=$(basename "$case_dir")
    mkdir "$name"
    cp go.mod go.sum "$name/"
    for dir in "$case_dir"/*/; do
        [ "$(basename "$dir")" = want ] || cp -R "${dir%/}" "$name/" || exit 1
    done
    chmod -R u+w "$name"
    sub=$(cat "$case_dir/pkg")
    cd "$name/${sub#*/}" || exit 1
    want=$case_dir/want
    if [ -f "$want/wire_errs.txt" ]; then
        printf '//go:build !wireinject\n\npackage main\n' > wire_gen.go
        cp wire_gen.go before
        if "$bin" >output 2>&1; then echo '意外接受非法输入'; exit 1; fi
        if rg 'panicked|invalid Go syntax|unknown package:|go: updates to go.mod' output; then exit 1; fi
        cmp before wire_gen.go || exit 1
        exit 0
    fi
    set --
    if [ -f "$case_dir/header" ]; then set -- -header_file "$case_dir/header"; fi
    "$bin" "$@" || exit 1
    if [ -s "$want/wire_gen.go" ]; then
        diff -u "$want/wire_gen.go" wire_gen.go || exit 1
    else
        test ! -e wire_gen.go || exit 1
    fi
    go run -p=2 . > actual || exit 1
    diff -u "$want/program_out.txt" actual
)
for case_dir in "$wire"/internal/wire/testdata/*; do
    [ -f "$case_dir/pkg" ] || continue
    if check > log 2>&1; then
        passed=$((passed+1))
    else
        failed=$((failed+1))
        echo "失败：$(basename "$case_dir")"
        head -20 log
    fi
done
echo "通过 ${passed}，失败 $failed"
test "$failed" = 0 && test "$passed" = 70
