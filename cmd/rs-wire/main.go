package main

import (
	"bufio"
	"crypto/sha256"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"runtime/debug"
	"strings"
	"time"
)

const releases = "https://github.com/MZmiao/rs-wire/releases/download"

func main() {
	if err := run(); err != nil {
		if e, ok := err.(*exec.ExitError); ok {
			os.Exit(e.ExitCode())
		}
		fmt.Fprintln(os.Stderr, "rs-wire:", err)
		os.Exit(1)
	}
}

func run() error {
	info, ok := debug.ReadBuildInfo()
	if !ok {
		return fmt.Errorf("missing Go build information")
	}
	version := info.Main.Version
	asset, err := release(version, runtime.GOOS, runtime.GOARCH)
	if err != nil {
		return err
	}
	if len(os.Args) == 2 && os.Args[1] == "--version" {
		fmt.Println("rs-wire", version[1:])
		return nil
	}
	dir, err := os.UserCacheDir()
	if err != nil {
		return err
	}
	bin, err := fetch(filepath.Join(dir, "rs-wire"), releases, version, asset)
	if err != nil {
		return err
	}
	cmd := exec.Command(bin, os.Args[1:]...)
	cmd.Stdin = os.Stdin
	cmd.Stdout = os.Stdout
	cmd.Stderr = os.Stderr
	return cmd.Run()
}

func release(version, osName, arch string) (string, error) {
	if !regexp.MustCompile("^v(0|[1-9][0-9]*)[.](0|[1-9][0-9]*)[.](0|[1-9][0-9]*)$").MatchString(version) {
		return "", fmt.Errorf("no release for %q; use go install github.com/MZmiao/rs-wire/cmd/rs-wire@latest", version)
	}
	target := osName + "-" + arch
	switch target {
	case "darwin-arm64", "darwin-amd64", "linux-amd64", "linux-arm64":
		return "rs-wire-" + target, nil
	case "windows-amd64":
		return "rs-wire-" + target + ".exe", nil
	default:
		return "", fmt.Errorf("no release for %s; build with Cargo", target)
	}
}

func download(url string) (io.ReadCloser, error) {
	client := http.Client{Timeout: 2 * time.Minute}
	resp, err := client.Get(url)
	if err != nil {
		return nil, err
	}
	if resp.StatusCode != http.StatusOK {
		resp.Body.Close()
		return nil, fmt.Errorf("%s: %s", url, resp.Status)
	}
	return resp.Body, nil
}

func fetch(cache, base, version, asset string) (string, error) {
	dir := filepath.Join(cache, version)
	path := filepath.Join(dir, asset)
	if _, err := os.Stat(path); err == nil {
		return path, nil
	} else if !os.IsNotExist(err) {
		return "", err
	}
	url := base + "/" + version + "/"
	manifest, err := download(url + "SHA256SUMS")
	if err != nil {
		return "", err
	}
	defer manifest.Close()
	var want string
	lines := bufio.NewScanner(manifest)
	for lines.Scan() {
		f := strings.Fields(lines.Text())
		if len(f) == 2 && f[1] == asset {
			want = f[0]
			break
		}
	}
	if err := lines.Err(); err != nil {
		return "", err
	}
	if want == "" {
		return "", fmt.Errorf("missing SHA256SUMS entry for %s", asset)
	}
	body, err := download(url + asset)
	if err != nil {
		return "", err
	}
	defer body.Close()
	if err := os.MkdirAll(dir, 0700); err != nil {
		return "", err
	}
	tmp, err := os.CreateTemp(dir, ".download-*")
	if err != nil {
		return "", err
	}
	defer os.Remove(tmp.Name())
	hash := sha256.New()
	_, copyErr := io.Copy(io.MultiWriter(tmp, hash), body)
	closeErr := tmp.Close()
	if copyErr != nil {
		return "", copyErr
	}
	if closeErr != nil {
		return "", closeErr
	}
	if fmt.Sprintf("%x", hash.Sum(nil)) != want {
		return "", fmt.Errorf("SHA-256 mismatch for %s", asset)
	}
	if err := os.Chmod(tmp.Name(), 0700); err != nil {
		return "", err
	}
	if err := os.Rename(tmp.Name(), path); err != nil {
		return "", err
	}
	return path, nil
}
