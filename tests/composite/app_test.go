package app

import "testing"

func TestComposite(t *testing.T) {
	ids := [2]int{7, 11}
	a, err := initAll(ids, [3]int{1, 2, 3})
	if err != nil || a[0][0].ID != 7 || a[0][1].ID != 11 || a[1][0].ID != 14 {
		t.Fatal(a, err)
	}
	m, err := initGroups(ids)
	if err != nil || len(m["all"]) != 2 || m["all"][1].ID != 11 {
		t.Fatal(m, err)
	}
}
