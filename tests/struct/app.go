package app

import "example.org/shared/model"

type Labeler interface{ Label() string }
type Local struct {
	A, B   int
	hidden string
}
type App struct {
	Options Labeler
	Shared  *model.Client
}

func newClient() (*model.Client, func()) {
	c := new(model.Client)
	return c, func() { c.Closed++ }
}
