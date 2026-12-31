//go:build wireinject

package app

import (
	"example.org/shared/impl"
	"github.com/google/wire"
)

func initPair(n int) (Pair, func()) { panic(wire.Build(impl.Set, newPair)) }
func initReader() impl.Reader       { panic(wire.Build(newValue, wire.Bind(new(impl.Reader), new(Value)))) }
func fromArg(c *impl.Client) impl.Reader {
	panic(wire.Build(wire.Bind(new(impl.Reader), new(*impl.Client))))
}
