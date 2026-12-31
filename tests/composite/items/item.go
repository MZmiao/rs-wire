package model

import k "example.org/shared/keys"

type Client struct{ ID int }

const Width = 2

func Clients(ids [Width]int) (map[string]Client, error) {
	return map[string]Client{"one": {ID: ids[0]}, "two": {ID: ids[1]}}, nil
}
func Groups(clients map[string]Client) map[k.Key][]*Client {
	a, b := clients["one"], clients["two"]
	return map[k.Key][]*Client{"all": {&a, &b}}
}
