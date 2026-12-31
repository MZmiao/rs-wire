package main

import (
	"crypto/sha256"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"sync/atomic"
	"testing"
)

func TestRelease(t *testing.T) {
	for _, v := range []string{"(devel)", "v0.0.0-20260101000000-0123456789ab", "v1.2", "../v1.2.3"} {
		if _, err := release(v, "linux", "amd64"); err == nil {
			t.Errorf("accepted %s", v)
		}
	}
	if _, err := release("v0.1.0", "linux", "386"); err == nil {
		t.Fatal("unsupported target")
	}
	targets := map[[2]string]string{
		{"linux", "amd64"}:   "rs-wire-linux-amd64",
		{"linux", "arm64"}:   "rs-wire-linux-arm64",
		{"darwin", "arm64"}:  "rs-wire-darwin-arm64",
		{"darwin", "amd64"}:  "rs-wire-darwin-amd64",
		{"windows", "amd64"}: "rs-wire-windows-amd64.exe",
	}
	for target, want := range targets {
		got, err := release("v0.1.0", target[0], target[1])
		if err != nil || got != want {
			t.Fatalf("%s %v", got, err)
		}
	}
}

func TestFetch(t *testing.T) {
	const asset = "rs-wire-linux-amd64"
	const data = "release bytes"
	for _, mode := range []string{"valid", "wrong", "missing", "404"} {
		t.Run(mode, func(t *testing.T) {
			dir := t.TempDir()
			var requests atomic.Int32
			srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				requests.Add(1)
				switch r.URL.Path {
				case "/v0.1.0/SHA256SUMS":
					fmt.Fprintf(w, "%x  %s-other\n", sha256.Sum256([]byte(data)), asset)
					if mode != "missing" {
						fmt.Fprintf(w, "%x  %s\n", sha256.Sum256([]byte(data)), asset)
					}
				case "/v0.1.0/" + asset:
					if mode == "404" {
						http.NotFound(w, r)
						return
					}
					if mode == "wrong" {
						fmt.Fprint(w, "bad")
						return
					}
					fmt.Fprint(w, data)
				default:
					http.NotFound(w, r)
				}
			}))
			defer srv.Close()
			path, err := fetch(dir, srv.URL, "v0.1.0", asset)
			if mode != "valid" {
				if err == nil {
					t.Fatal("accepted invalid release")
				}
				if _, err := os.Stat(filepath.Join(dir, "v0.1.0", asset)); !os.IsNotExist(err) {
					t.Fatal("published invalid cache entry")
				}
				return
			}
			if err != nil {
				t.Fatal(err)
			}
			b, err := os.ReadFile(path)
			if err != nil || string(b) != data {
				t.Fatal(path, err)
			}
			srv.Close()
			p, err := fetch(dir, srv.URL, "v0.1.0", asset)
			if err != nil || p != path || requests.Load() != 2 {
				t.Fatal("offline cache", err)
			}
			if _, err := fetch(dir, srv.URL, "v0.2.0", asset); err == nil {
				t.Fatal("used wrong version")
			}
		})
	}
}
