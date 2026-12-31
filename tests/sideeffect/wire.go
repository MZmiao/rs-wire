//go:build wireinject

package app

import (
	_ "example.org/shared/register"
	"example.org/shared/state"
	"github.com/google/wire"
)

func ready() bool   { return state.Ready }
func initApp() bool { panic(wire.Build(ready)) }
