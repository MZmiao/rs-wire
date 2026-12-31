//go:build wireinject

package app

import (
	"example.org/shared/bundle"
	cfg "example.org/shared/first"
	svc "example.org/shared/service"
	"github.com/google/wire"
)

func initApp(c *cfg.Config, fail bool) (*svc.Service, func(), error) {
	panic(wire.Build(bundle.Set, svc.New))
}
