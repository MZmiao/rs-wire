//go:build wireinject

package style

import "github.com/google/wire"

// initResult 校验缩写、参数重名、清理函数和结构体零值。
func initResult(httpClient int) (Result, func(), error) { panic(wire.Build(newHTTPClient, newResult)) }

func initClient(id int) (*HTTPClient, func(), error) { panic(wire.Build(newHTTPClient)) }
