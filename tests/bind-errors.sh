#!/bin/sh
set -eu
bin=${1:-target/debug/rs-wire}
case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB
go mod init example.org/bad
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
printf '//go:build !wireinject\n\npackage bad\n' > original
cp original wire_gen.go
reject() {
 cat > wire.go <<GO
//go:build wireinject

package bad
import "github.com/google/wire"
type I interface{Read() int}
type C struct{}
func (*C) Read() int{return 1}
func New()*C{return nil}
func NewValue()C{return C{}}
type D struct{}
func (D) Read() string{return ""}
func Wrong()D{return D{}}
$2
GO
 if "$bin" >log 2>&1; then echo "accepted $1"; exit 1; fi
 cmp original wire_gen.go
 echo "$1"; head -2 log
}
reject missing 'func initI() I {panic(wire.Build(wire.Bind(new(I),new(*C))))}'
reject duplicate 'func initI() I {panic(wire.Build(New,wire.Bind(new(I),new(*C)),wire.Bind(new(I),new(*C))))}'
reject self 'func initI() I {panic(wire.Build(wire.Bind(new(I),new(I))))}'
reject receiver 'func initI() I {panic(wire.Build(NewValue,wire.Bind(new(I),new(C))))}'
reject signature 'func initI() I {panic(wire.Build(Wrong,wire.Bind(new(I),new(D))))}'
reject noninterface 'func initI() C {panic(wire.Build(New,wire.Bind(new(C),new(*C))))}'
reject scope 'var Set=wire.NewSet(wire.Bind(new(I),new(*C)))
func initI() I {panic(wire.Build(Set,New))}'
reject unused 'func initI() *C {panic(wire.Build(New,wire.Bind(new(I),new(*C))))}'
reject arity 'func initI() I {panic(wire.Build(New,wire.Bind(new(I))))}'
