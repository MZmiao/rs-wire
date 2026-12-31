package shared

import "testing"

func TestShared(t *testing.T) {
	events = ""
	s, close, err := initService(false)
	if err != nil || s == nil || s.client == nil || s.store.client != s.client || close == nil || events != "CS" {
		t.Fatalf("service=%v err=%v events=%q", s, err, events)
	}
	close()
	if events != "CSsc" {
		t.Fatal(events)
	}
}
func TestRollback(t *testing.T) {
	events = ""
	s, close, err := initService(true)
	if err != failed || s != nil || close != nil || events != "CSsc" {
		t.Fatalf("service=%v err=%v events=%q", s, err, events)
	}
}
