//go:build wireinject

package shared

import di "github.com/google/wire"

var clientSet = di.NewSet(newClient)
var storeSet = di.NewSet(clientSet, newStore)

func initStore() (*Store, func()) {
	di.Build(storeSet)
	return nil, nil
}
