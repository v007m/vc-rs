package main

import (
	"archive/tar"
	"archive/zip"
	"bytes"
	"errors"
	"fmt"
	"io"
	"path"
	"strings"

	"github.com/ulikunitz/xz"
)

// maxBinary is the most the binary may unpack to.
const maxBinary = 1 << 30

// entry is one file in an archive: its name, whether it is a regular file, and its contents.
type entry struct {
	name    string
	regular bool
	open    func() (io.Reader, error)
}

// extract gives the one binary in the archive, at its root or in its one top folder.
func extract(archive []byte, name, binary string) ([]byte, error) {
	var entries []entry
	var err error
	if strings.HasSuffix(name, ".zip") {
		entries, err = zipEntries(archive)
	} else {
		entries, err = tarXZEntries(archive)
	}
	if err != nil {
		return nil, fmt.Errorf("%s does not unpack: %w", name, err)
	}
	found, err := pick(entries, binary)
	if err != nil {
		return nil, fmt.Errorf("refusing %s: %w", name, err)
	}
	return readBinary(found)
}

// pick is the one entry named binary at the archive's root or in its one top folder.
func pick(entries []entry, binary string) (*entry, error) {
	var found *entry
	for i, e := range entries {
		clean := path.Clean(e.name)
		if clean != binary && (path.Base(clean) != binary || strings.Count(clean, "/") != 1) {
			continue
		}
		if found != nil || !e.regular {
			return nil, fmt.Errorf("its %s is not one regular file", binary)
		}
		found = &entries[i]
	}
	if found == nil {
		return nil, fmt.Errorf("it holds no %s", binary)
	}
	return found, nil
}

func readBinary(e *entry) ([]byte, error) {
	r, err := e.open()
	if err != nil {
		return nil, err
	}
	data, err := io.ReadAll(io.LimitReader(r, maxBinary+1))
	if err != nil {
		return nil, err
	}
	if len(data) > maxBinary {
		return nil, errors.New("the binary is over 1 GiB")
	}
	return data, nil
}

// tarXZEntries reads a .tar.xz; a file's contents are read as the tar reader reaches it, so each
// entry is kept in memory only when it could be the binary.
func tarXZEntries(archive []byte) ([]entry, error) {
	xr, err := xz.NewReader(bytes.NewReader(archive))
	if err != nil {
		return nil, err
	}
	tr := tar.NewReader(xr)
	var entries []entry
	for {
		hdr, err := tr.Next()
		if errors.Is(err, io.EOF) {
			return entries, nil
		}
		if err != nil {
			return nil, err
		}
		data, err := io.ReadAll(io.LimitReader(tr, maxBinary+1))
		if err != nil {
			return nil, err
		}
		entries = append(entries, entry{name: hdr.Name, regular: hdr.Typeflag == tar.TypeReg,
			open: func() (io.Reader, error) { return bytes.NewReader(data), nil }})
	}
}

func zipEntries(archive []byte) ([]entry, error) {
	zr, err := zip.NewReader(bytes.NewReader(archive), int64(len(archive)))
	if err != nil {
		return nil, err
	}
	entries := make([]entry, 0, len(zr.File))
	for _, f := range zr.File {
		entries = append(entries, entry{name: f.Name, regular: f.Mode().IsRegular(),
			open: func() (io.Reader, error) { return f.Open() }})
	}
	return entries, nil
}
