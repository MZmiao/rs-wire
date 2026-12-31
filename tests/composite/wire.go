//go:build wireinject

package app

import (
	data "example.org/shared/items"
	keys "example.org/shared/keys"
	"github.com/google/wire"
)

func initAll(ids [2]int, extra [3]int) (*[2][]*data.Client, error) {
	panic(wire.Build(data.Clients, data.Groups, combine))
}
func initGroups(ids [data.Width]int) (map[keys.Key][]*data.Client, error) {
	panic(wire.Build(data.Clients, data.Groups))
}
