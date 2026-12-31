#!/bin/sh
set -eu
bin=$PWD/target/debug/rs-wire
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp tests/shared/*.go "$work/"
cd "$work"
export GOWORK=off GOMAXPROCS=2 GOMEMLIMIT=2560MiB
go mod init example.org/shared
go mod edit -require=github.com/google/wire@v0.7.0
go mod download github.com/google/wire
printf '//go:build !wireinject

package shared
' > original
cp original wire_gen.go
reject() {
  if "$bin" 2>log; then exit 1; fi
  rg -F "$1" log
  cmp original wire_gen.go
}
cp wire.go input
sed 's/newClient, //' input > wire.go
reject 'missing provider'
sed 's/newClient, /newClient, newClient, /' input > wire.go
reject 'duplicate provider'
sed 's/newClient, /providers, /' input > wire.go
reject 'cycle'
cp input wire.go
sed 's/newClient()/newClient(s *Store)/' service.go > temp && mv temp service.go
reject 'cycle'
mkdir arrays
cp original wire_gen.go arrays/
cd arrays
cat > wire.go <<'EOF_GO'
//go:build wireinject

package shared
import "github.com/google/wire"
func provide() [2]int { return [2]int{} }
func consume(ids [3]int) int { return ids[0] }
func initSize() int { panic(wire.Build(provide, consume)) }
EOF_GO
reject 'missing provider: [3]int'
sed 's/\[3\]int/[1 + 1]int/' wire.go > temp && mv temp wire.go
reject 'unsupported signature'
cat > input <<'EOF_GO'
//go:build wireinject

package shared
import "github.com/google/wire"
type Config struct { A, B int; Ignore string `wire:"-"`; Self *Config }
func initConfig(n int) Config { panic(wire.Build(wire.Struct(new(Config), "FIELD"))) }
EOF_GO
sed 's/FIELD/Missing/' input > wire.go
reject 'unknown field'
sed 's/FIELD/Ignore/' input > wire.go
reject 'ignored field'
sed 's/FIELD/*/' input > wire.go
reject 'multiple fields'
sed 's/FIELD/Self/' input > wire.go
reject 'cycle'
sed 's/new(Config)/new(int)/' input > wire.go
reject 'not a struct'
sed 's/n int/n int, c *Config/;s/FIELD/A/' input > wire.go
reject 'duplicate provider'
sed 's/n int//;s/FIELD/A/' input > wire.go
reject 'missing provider'
cat > wire.go <<'EOF_GO'
//go:build wireinject

package shared
import "github.com/google/wire"
type S struct { N int }
func bad(n int) *S { panic(wire.Build(wire.Struct(new(*S), "*"))) }
EOF_GO
reject 'not a struct'
cat > wire.go <<'EOF_GO'
//go:build wireinject

package shared
import "github.com/google/wire"
func text() string {return "x"}
func extra() int {return 1}
func bad() string {panic(wire.Build(text,extra))}
EOF_GO
reject 'unused provider'
sed 's/text,extra/text,wire.Value(42)/' wire.go > temp && mv temp wire.go
reject 'unused value'
