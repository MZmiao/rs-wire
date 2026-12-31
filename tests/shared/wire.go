//go:build wireinject

package shared

import "github.com/google/wire"

var providers = wire.NewSet(newClient, newStore, newService)

func initService(fail bool) (*Service, func(), error) {
	panic(wire.Build(providers))
}
