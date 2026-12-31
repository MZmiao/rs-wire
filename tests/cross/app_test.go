package app

import (
	"example.org/shared/first"
	"testing"
)

func TestCross(t *testing.T) {
	c := new(client.Config)
	s, close, err := initApp(c, false)
	if err != nil || !s.Shared || c.Events != "AB" {
		t.Fatalf("%v %v %q", s, err, c.Events)
	}
	close()
	if c.Events != "ABba" {
		t.Fatal(c.Events)
	}
	c.Events = ""
	s, close, err = initApp(c, true)
	if s != nil || close != nil || err == nil || c.Events != "ABba" {
		t.Fatal(c.Events)
	}
}
