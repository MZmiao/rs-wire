package app

import "example.org/shared/impl"

type Value int

func (v Value) Read() int { return int(v) }
func newValue() Value     { return 42 }

type Pair struct {
	A impl.Reader
	B *impl.Client
}

func newPair(a impl.Reader, b *impl.Client) Pair { return Pair{a, b} }
