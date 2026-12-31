package model

type Client struct{ Closed int }
type Options struct {
	*Client
	Name string
	Skip string `json:"skip" wire:"-"`
}

func (o *Options) Label() string { return o.Name }
