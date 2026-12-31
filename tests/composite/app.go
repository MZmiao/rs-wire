package app

import (
	x "example.org/shared/items"
	y "example.org/shared/keys"
)

func combine(m map[y.Key][]*x.Client, all map[string]x.Client, extra [3]int) *[2][]*x.Client {
	return &[2][]*x.Client{m["all"], {&x.Client{ID: all["two"].ID + extra[2]}}}
}
