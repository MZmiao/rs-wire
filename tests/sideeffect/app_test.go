package app

import "testing"

func TestRegistered(t *testing.T) {
	if !initApp() {
		t.Fatal("匿名导入未执行初始化")
	}
}
