package app

import (
	"example.org/shared/impl"
	"testing"
)

func TestBind(t *testing.T) {
	p, close := initPair(8)
	if p.A != p.B || p.A.Read() != 8 {
		t.Fatal(p)
	}
	close()
	if p.A.Read() != 9 {
		t.Fatal(p)
	}
	if initReader().Read() != 42 {
		t.Fatal("value receiver")
	}
	c := new(impl.Client)
	if fromArg(c) != c {
		t.Fatal("input instance")
	}
}
