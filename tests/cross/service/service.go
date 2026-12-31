package service

import (
	"errors"
	one "example.org/shared/first"
	two "example.org/shared/second"
)

type Service struct{ Shared bool }

func New(a *one.Client, b *two.Client, fail bool) (*Service, error) {
	if fail {
		return nil, errors.New("failed")
	}
	return &Service{a == b.First}, nil
}
