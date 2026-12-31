package client

import a "example.org/shared/first"

type Client struct{ First *a.Client }

func New(c *a.Client) (*Client, func()) {
	c.Config.Events += "B"
	return &Client{c}, func() { c.Config.Events += "b" }
}
