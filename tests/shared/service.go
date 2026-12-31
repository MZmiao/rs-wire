package shared

import "errors"

type Client struct{ id int }
type Store struct{ client *Client }
type Service struct {
	store  *Store
	client *Client
}

var events string
var failed = errors.New("service failed")

func newClient() (*Client, func()) {
	events += "C"
	return &Client{}, func() { events += "c" }
}
func newStore(c *Client) (*Store, func()) {
	events += "S"
	return &Store{c}, func() { events += "s" }
}
func newService(s *Store, c *Client, fail bool) (*Service, error) {
	if fail {
		return nil, failed
	}
	return &Service{s, c}, nil
}
