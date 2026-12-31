package shared

import "testing"

func TestIndependentInjector(t *testing.T) {
	events = ""
	a, closeA := initStore()
	b, closeB := initStore()
	if a.client == b.client || events != "CSCS" {
		t.Fatal(events)
	}
	closeB()
	closeA()
	if events != "CSCSscsc" {
		t.Fatal(events)
	}
}
