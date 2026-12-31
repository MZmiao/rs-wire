package client

import "github.com/google/wire"

type Config struct{ Events string }
type Client struct{ Config *Config }

func New(c *Config) (*Client, func()) {
	c.Events += "A"
	return &Client{c}, func() { c.Events += "a" }
}

var Set = wire.NewSet(New)
