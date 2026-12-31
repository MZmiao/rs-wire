package app

import (
	"example.org/shared/model"
	"testing"
)

func TestStruct(t *testing.T) {
	a, close := initApp("test")
	o := a.Options.(*model.Options)
	if o.Client == nil || o.Client != a.Shared || o.Skip != "" || a.Options.Label() != "test" {
		t.Fatal(o)
	}
	close()
	if a.Shared.Closed != 1 {
		t.Fatal(a.Shared.Closed)
	}
	if got := selected(7, "x"); got != (Local{B: 7, hidden: "x"}) {
		t.Fatal(got)
	}
	if got := empty(); got != (Local{}) {
		t.Fatal(got)
	}
}
