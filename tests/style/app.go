package style

type HTTPClient struct{ ID int }
type Result struct{ Client *HTTPClient }

func newHTTPClient(id int) (*HTTPClient, func(), error) { return &HTTPClient{id}, func() {}, nil }
func newResult(c *HTTPClient) Result                    { return Result{c} }

func (c *HTTPClient) IDValue() int { return c.ID }
