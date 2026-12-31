//go:build wireinject

package app

import (
	m "example.org/shared/model"
	di "github.com/google/wire"
)

var options = di.NewSet(newClient, di.Struct(new(m.Options), "*"), di.Bind(new(Labeler), new(*m.Options)))

func initApp(name string) (*App, func()) { panic(di.Build(options, di.Struct(new(App), "*"))) }
func selected(n int, s string) Local     { panic(di.Build(di.Struct(new(Local), "hidden", "B"))) }
func empty() Local                       { panic(di.Build(di.Struct(new(Local)))) }
