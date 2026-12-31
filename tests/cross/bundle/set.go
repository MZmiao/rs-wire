package bundle

import (
	"example.org/shared/first"
	other "example.org/shared/second"
	"github.com/google/wire"
)

var Set = wire.NewSet(client.Set, other.New)
