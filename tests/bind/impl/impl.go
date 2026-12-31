package impl

import di "github.com/google/wire"

type Reader interface{ Read() int }
type Base struct{ N int }
type Client struct{ *Base }

func (c *Base) Read() int { return c.N }
func New(n int) (*Client, func()) {
	c := &Client{&Base{n}}
	return c, func() { c.N++ }
}

var Set = di.NewSet(di.Bind(new(Reader), new(*Client)), New)
