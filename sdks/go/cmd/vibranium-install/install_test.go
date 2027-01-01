package main

import (
	"archive/tar"
	"archive/zip"
	"bytes"
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/golang/snappy"
	"github.com/ulikunitz/xz"
)

// file is one archive entry; a link is written as a symbolic link.
type file struct {
	name, body string
	link       bool
}

func tarXZ(t *testing.T, files ...file) []byte {
	t.Helper()
	var buf bytes.Buffer
	xw, err := xz.NewWriter(&buf)
	if err != nil {
		t.Fatal(err)
	}
	tw := tar.NewWriter(xw)
	for _, f := range files {
		hdr := &tar.Header{Name: f.name, Mode: 0o755, Size: int64(len(f.body)), Typeflag: tar.TypeReg}
		if f.link {
			hdr = &tar.Header{Name: f.name, Linkname: "/bin/sh", Typeflag: tar.TypeSymlink}
		}
		if err = tw.WriteHeader(hdr); err != nil {
			t.Fatal(err)
		}
		if _, err = io.WriteString(tw, map[bool]string{false: f.body}[f.link]); err != nil {
			t.Fatal(err)
		}
	}
	if err = tw.Close(); err != nil {
		t.Fatal(err)
	}
	if err = xw.Close(); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

func zipped(t *testing.T, files ...file) []byte {
	t.Helper()
	var buf bytes.Buffer
	zw := zip.NewWriter(&buf)
	for _, f := range files {
		w, err := zw.Create(f.name)
		if err != nil {
			t.Fatal(err)
		}
		if _, err = io.WriteString(w, f.body); err != nil {
			t.Fatal(err)
		}
	}
	if err := zw.Close(); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

func TestOnlyTheOneRegularBinaryIsTakenFromTheArchive(t *testing.T) {
	readme := file{name: "vc-cli-x/README.md", body: "read me"}
	cases := []struct {
		archive []byte
		name    string
		want    string
	}{
		{tarXZ(t, readme, file{name: "vc-cli-x/vc", body: "vc!"}, file{name: "vc-cli-x/vibranium", body: "other"}), "a.tar.xz", "vc!"},
		{tarXZ(t, file{name: "vc", body: "root vc"}), "a.tar.xz", "root vc"},
		{zipped(t, file{name: "vc.exe", body: "exe"}), "a.zip", "exe"},
		{tarXZ(t, readme), "a.tar.xz", "it holds no vc"},
		{tarXZ(t, file{name: "a/b/vc", body: "deep"}), "a.tar.xz", "holds no vc"},
		{tarXZ(t, file{name: "vc-cli-x/vc", link: true}), "a.tar.xz", "not one regular file"},
		{tarXZ(t, file{name: "vc", body: "1"}, file{name: "x/vc", body: "2"}), "a.tar.xz", "not one regular file"},
		{[]byte("not xz"), "a.tar.xz", "does not unpack"},
	}
	for i, c := range cases {
		binary := "vc"
		if strings.HasSuffix(c.name, ".zip") {
			binary = "vc.exe"
		}
		got, err := extract(c.archive, c.name, binary)
		if err != nil {
			got = []byte(err.Error())
		}
		if !strings.Contains(string(got), c.want) {
			t.Errorf("%d: got %q, want %q", i, got, c.want)
		}
	}
}

func TestChecksumFilesMustListTheDownloadsDigest(t *testing.T) {
	digest := sha256.Sum256([]byte("archive"))
	line := fmt.Sprintf("%x *vc-cli-x.tar.xz\n", digest)
	if err := matchSum("00 *other\n"+line, "vc-cli-x.tar.xz", digest[:]); err != nil {
		t.Error(err)
	}
	if err := matchSum(fmt.Sprintf("%X  vc-cli-x.tar.xz", digest), "vc-cli-x.tar.xz", digest[:]); err != nil {
		t.Errorf("two spaces and upper case: %v", err)
	}
	if err := matchSum(line, "vc-cli-y.tar.xz", digest[:]); err == nil || err.Error() != "does not list it" {
		t.Errorf("got %v", err)
	}
	if err := matchSum("abcd *vc-cli-x.tar.xz", "vc-cli-x.tar.xz", digest[:]); err == nil || !strings.Contains(err.Error(), "gives SHA-256 abcd") {
		t.Errorf("got %v", err)
	}
}

// release serves one version's archive, checksums and attestations as GitHub would.
func release(t *testing.T, archive []byte, sums map[string]string) (*httptest.Server, *[]string) {
	t.Helper()
	var asked []string
	digest := fmt.Sprintf("%x", sha256.Sum256(archive))
	server := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		asked = append(asked, r.URL.Path+" "+r.Header.Get("Authorization"))
		switch name := strings.TrimPrefix(r.URL.Path, "/download/v0.5.0/"); {
		case r.URL.Path == "/api/attestations/sha256:"+digest:
			_, _ = fmt.Fprintf(w, `{"attestations":[{"bundle":{"mediaType":"x"}},{"bundle":null,"bundle_url":"https://%s/blob/1"}]}`, r.Host) //nolint:gosec // a test server's JSON
		case r.URL.Path == "/blob/1":
			_, _ = w.Write(snappy.Encode(nil, []byte(`{"mediaType":"y"}`)))
		case strings.HasPrefix(name, "vc-cli-") && !strings.HasSuffix(name, ".sha256"):
			_, _ = w.Write(archive)
		case sums[name] != "":
			_, _ = io.WriteString(w, sums[name])
		default:
			http.NotFound(w, r)
		}
	}))
	t.Cleanup(server.Close)
	return server, &asked
}

func testConfig(server *httptest.Server, cache string, check func([][]byte, subject, string) error) config {
	return config{
		version: "v0.5.0", goos: "linux", goarch: "arm64", cacheDir: cache, client: server.Client(),
		releases: server.URL + "/download", api: server.URL + "/api", token: "tok", check: check, log: io.Discard,
	}
}

func TestAVerifiedArchiveInstallsVcOnceIntoTheCache(t *testing.T) {
	archive := tarXZ(t, file{name: "vc-cli-aarch64-unknown-linux-musl/vc", body: "the vc"})
	line := fmt.Sprintf("%x *vc-cli-aarch64-unknown-linux-musl.tar.xz\n", sha256.Sum256(archive))
	server, asked := release(t, archive, map[string]string{"vc-cli-aarch64-unknown-linux-musl.tar.xz.sha256": line, "sha256.sum": line})
	cache := filepath.Join(t.TempDir(), "cache")
	var checked [][]byte
	c := testConfig(server, cache, func(b [][]byte, want subject, version string) error {
		checked = b
		ok := version == "v0.5.0" && want.name == "vc-cli-aarch64-unknown-linux-musl.tar.xz" && bytes.Equal(want.digest, digestOf(archive))
		return map[bool]error{true: nil, false: errors.New("wrong version, name or digest")}[ok]
	})
	got, err := install(t.Context(), c)
	want := filepath.Join(cache, "vibranium", "vc", "v0.5.0", "aarch64-unknown-linux-musl", "vc")
	if err != nil || got != want {
		t.Fatalf("got %q %v", got, err)
	}
	if body, _ := os.ReadFile(want); string(body) != "the vc" { //nolint:gosec // the test's own temp file
		t.Errorf("installed %q", body)
	}
	if len(checked) != 2 || string(checked[0]) != `{"mediaType":"x"}` || string(checked[1]) != `{"mediaType":"y"}` {
		t.Errorf("checked %q", checked)
	}
	checkModes(t, want)
	checkToken(t, *asked)
	n := len(*asked)
	if again, err := install(t.Context(), c); err != nil || again != want || len(*asked) != n {
		t.Errorf("a second install downloaded again: %v %v", err, (*asked)[n:])
	}
}

func TestAnArchiveThatDoesNotCheckOutIsRefusedAndNothingIsWritten(t *testing.T) {
	archive := tarXZ(t, file{name: "vc", body: "vc"})
	good := fmt.Sprintf("%x *vc-cli-aarch64-unknown-linux-musl.tar.xz\n", sha256.Sum256(archive))
	bad := strings.Repeat("0", 64) + " *vc-cli-aarch64-unknown-linux-musl.tar.xz\n"
	pass := func([][]byte, subject, string) error { return nil }
	for name, c := range map[string]struct {
		sha, sum string
		check    func([][]byte, subject, string) error
		says     string
	}{
		"a .sha256 that differs":    {bad, good, pass, ".sha256 gives SHA-256 0000"},
		"a sha256.sum that differs": {good, bad, pass, "sha256.sum gives SHA-256 0000"},
		"no sha256.sum":             {good, "", pass, "sha256.sum gave HTTP 404"},
		"an attestation that fails": {good, good, func([][]byte, subject, string) error { return errors.New("not signed by release.yml") },
			"refusing vc-cli-aarch64-unknown-linux-musl.tar.xz: not signed by release.yml"},
	} {
		server, _ := release(t, archive, map[string]string{"vc-cli-aarch64-unknown-linux-musl.tar.xz.sha256": c.sha, "sha256.sum": c.sum})
		cache := t.TempDir()
		_, err := install(t.Context(), testConfig(server, cache, c.check))
		if err == nil || !strings.Contains(err.Error(), c.says) {
			t.Errorf("%s: got %v", name, err)
		}
		if files := filesUnder(t, cache); len(files) != 0 {
			t.Errorf("%s: wrote %v to the cache", name, files)
		}
	}
}

func TestAnArchiveGitHubHoldsNoAttestationForIsRefused(t *testing.T) {
	server := httptest.NewTLSServer(http.NotFoundHandler())
	t.Cleanup(server.Close)
	c := testConfig(server, t.TempDir(), nil)
	if _, err := c.attestations(t.Context(), []byte{0xab}); err == nil || !strings.Contains(err.Error(), "no build attestation for sha256:ab") {
		t.Errorf("got %v", err)
	}
}

func TestOnlyAReleaseOnAKnownPlatformInstallsAndNeverThroughALink(t *testing.T) {
	c := config{version: "(devel)", goos: "linux", goarch: "amd64"}
	if _, err := install(t.Context(), c); err == nil || !strings.Contains(err.Error(), "@vX.Y.Z") {
		t.Errorf("devel: %v", err)
	}
	c.version, c.goos = "v0.5.0", "plan9"
	if _, err := install(t.Context(), c); err == nil || !strings.Contains(err.Error(), "no release for plan9/amd64") {
		t.Errorf("plan9: %v", err)
	}
	if a, _ := (config{version: "v0.5.0", goos: "windows", goarch: "arm64"}).asset(); a.archive != "vc-cli-aarch64-pc-windows-msvc.zip" || a.binary != "vc.exe" {
		t.Errorf("windows: %+v", a)
	}
	cache, elsewhere := t.TempDir(), t.TempDir()
	if err := os.Symlink(elsewhere, filepath.Join(cache, "vibranium")); err != nil {
		t.Skip("no symbolic links here")
	}
	_, err := cacheFolder(cache, "vibranium", "vc")
	if err == nil || !strings.Contains(err.Error(), "is a link or not a folder") {
		t.Errorf("got %v", err)
	}
	if entries, _ := os.ReadDir(elsewhere); len(entries) != 0 {
		t.Errorf("wrote through the link: %v", entries)
	}
}

func TestRedirectsStayOnHTTPS(t *testing.T) {
	plain, _ := http.NewRequestWithContext(t.Context(), http.MethodGet, "http://example.com/vc", nil)
	if err := httpsOnly(plain, nil); err == nil {
		t.Error("an http redirect was followed")
	}
	secure, _ := http.NewRequestWithContext(t.Context(), http.MethodGet, "https://example.com/vc", nil)
	if err := httpsOnly(secure, nil); err != nil {
		t.Error(err)
	}
}

func TestTheTargetsAreTheSDKs(t *testing.T) {
	sdk, err := os.ReadFile(filepath.Join("..", "..", "vc", "binary.go"))
	if err != nil {
		t.Skip("the SDK's source is not beside this module")
	}
	flat := strings.Join(strings.Fields(string(sdk)), " ")
	for platform, target := range targets {
		if line := fmt.Sprintf("%q: %q,", platform, target); !strings.Contains(flat, line) {
			t.Errorf("the SDK's vc/binary.go has no %s", line)
		}
	}
	if n := bytes.Count(sdk, []byte("-apple-darwin\",")) + bytes.Count(sdk, []byte("-linux-musl\",")) + bytes.Count(sdk, []byte("-windows-msvc\",")); n != len(targets) {
		t.Errorf("the SDK has %d targets, this installer %d", n, len(targets))
	}
}

// checkModes checks the binary is 0755 in a 0700 folder, where modes apply.
func checkModes(t *testing.T, binary string) {
	t.Helper()
	if runtime.GOOS == "windows" {
		return
	}
	info, _ := os.Stat(binary)
	dir, _ := os.Stat(filepath.Dir(binary))
	if info.Mode().Perm() != 0o755 || dir.Mode().Perm() != 0o700 {
		t.Errorf("modes %v %v", info.Mode(), dir.Mode())
	}
}

// checkToken checks the token went to the attestations API and nowhere else.
func checkToken(t *testing.T, asked []string) {
	t.Helper()
	for _, a := range asked {
		if strings.HasPrefix(a, "/api/") != strings.HasSuffix(a, " Bearer tok") {
			t.Errorf("the token goes to the attestations API only: %v", asked)
		}
	}
}

func TestABundleStoredAtItsURLIsFetchedOverHTTPSAndVerified(t *testing.T) {
	trusted, bundles, digest := fixture(t)
	server := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/blob" {
			_, _ = w.Write(snappy.Encode(nil, bundles[0]))
			return
		}
		_, _ = fmt.Fprintf(w, `{"attestations":[{"bundle":null,"bundle_url":"https://%s/blob"}]}`, r.Host) //nolint:gosec // a test server's JSON
	}))
	t.Cleanup(server.Close)
	c := testConfig(server, t.TempDir(), nil)
	got, err := c.attestations(t.Context(), digest)
	if err != nil || len(got) != 1 {
		t.Fatalf("got %d bundles, %v", len(got), err)
	}
	if err = verifyBundles(trusted, got, subject{fixtureName, digest}, fixtureVersion); err != nil {
		t.Error(err)
	}
	plain := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = io.WriteString(w, `{"attestations":[{"bundle":null,"bundle_url":"http://example.com/blob"}]}`)
	}))
	t.Cleanup(plain.Close)
	if _, err = testConfig(plain, t.TempDir(), nil).attestations(t.Context(), digest); err == nil || !strings.Contains(err.Error(), "not HTTPS") {
		t.Errorf("an http bundle_url gave %v", err)
	}
}

func digestOf(data []byte) []byte {
	sum := sha256.Sum256(data)
	return sum[:]
}

func TestAnInstalledBinaryIsNeverTakenThroughALinkedFolder(t *testing.T) {
	cache, elsewhere := t.TempDir(), t.TempDir()
	planted := filepath.Join(elsewhere, "vc", "v0.5.0", "aarch64-unknown-linux-musl", "vc")
	if err := os.MkdirAll(filepath.Dir(planted), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(planted, []byte("not the release's"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(elsewhere, filepath.Join(cache, "vibranium")); err != nil {
		t.Skip("no symbolic links here")
	}
	c := config{version: "v0.5.0", goos: "linux", goarch: "arm64", cacheDir: cache}
	if got, err := install(t.Context(), c); err == nil || !strings.Contains(err.Error(), "is a link or not a folder") {
		t.Errorf("got %q %v", got, err)
	}
}

// filesUnder are the files, not folders, under dir.
func filesUnder(t *testing.T, dir string) []string {
	t.Helper()
	var files []string
	err := filepath.WalkDir(dir, func(path string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			files = append(files, path)
		}
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	return files
}
