package main

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
)

// place writes binary as name in dir, a folder cacheFolder checked, by renaming a fully written
// 0755 temp file into place, so a half-written binary is never run.
func place(dir, name string, binary []byte) error {
	tmp, err := os.CreateTemp(dir, ".vc-*")
	if err != nil {
		return err
	}
	defer func() { _ = os.Remove(tmp.Name()) }()
	if _, err = tmp.Write(binary); err != nil {
		_ = tmp.Close()
		return err
	}
	if err = tmp.Sync(); err != nil {
		_ = tmp.Close()
		return err
	}
	if err = tmp.Close(); err != nil {
		return err
	}
	if err = os.Chmod(tmp.Name(), 0o755); err != nil { //nolint:gosec // a binary: it must be executable
		return err
	}
	return os.Rename(tmp.Name(), filepath.Join(dir, name))
}

// cacheFolder is base/folders..., each folder made or checked by folderAt, before anything is
// written under it.
func cacheFolder(base string, folders ...string) (string, error) {
	if err := os.MkdirAll(base, 0o700); err != nil {
		return "", err
	}
	dir := base
	for _, folder := range folders {
		dir = filepath.Join(dir, folder)
		if err := folderAt(dir); err != nil {
			return "", err
		}
	}
	return dir, nil
}

// folderAt makes dir 0700, or checks that it is a folder and no link and closes it to 0700, as
// only its owner may write what the installer trusts there.
func folderAt(dir string) error {
	info, err := os.Lstat(dir)
	if errors.Is(err, fs.ErrNotExist) {
		return os.Mkdir(dir, 0o700)
	}
	if err != nil {
		return err
	}
	if !info.IsDir() || info.Mode()&fs.ModeSymlink != 0 {
		return fmt.Errorf("refusing %s: it is a link or not a folder", dir)
	}
	if info.Mode().Perm()&0o077 != 0 {
		return os.Chmod(dir, 0o700) //nolint:gosec // a folder: 0700 is its owner only
	}
	return nil
}
