package main

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"

	"github.com/v007m/vc-rs/sdks/go/internal/buildstatus"
)

// clearBuild removes .vibranium/build/go/, and nothing outside the project: it refuses when
// .vibranium, .vibranium/build or the folder itself leads outside the root or does not resolve
// (a link loop), or the folder is a link, as the build would write there (D1115, D1139).
func clearBuild(root string) error {
	resolvedRoot, err := filepath.EvalSymlinks(root)
	if err != nil {
		return err
	}
	inside := resolvedRoot + string(filepath.Separator)
	folder := root
	for _, part := range strings.Split(strings.Trim(buildstatus.Root, "/"), "/") {
		folder = filepath.Join(folder, part)
		exists, err := checkInside(folder, inside, part == "go")
		if err != nil {
			return fmt.Errorf("%s leads outside the project; remove it by hand: %w", rel(root, folder), err)
		}
		if !exists {
			return nil
		}
	}
	return os.RemoveAll(folder)
}

// errOutside is a folder that resolves outside the project, or is a link where none may be.
var errOutside = errors.New("it resolves outside the project root")

// checkInside reports whether folder exists, and an error when it resolves outside inside, does
// not resolve, or is a link while noLink.
func checkInside(folder, inside string, noLink bool) (bool, error) {
	info, err := os.Lstat(folder)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return true, err
	}
	resolved, err := filepath.EvalSymlinks(folder)
	if err != nil {
		return true, err
	}
	if !strings.HasPrefix(resolved+string(filepath.Separator), inside) || (noLink && info.Mode()&fs.ModeSymlink != 0) {
		return true, errOutside
	}
	return true, nil
}

func rel(root, path string) string {
	if r, err := filepath.Rel(root, path); err == nil {
		return filepath.ToSlash(r)
	}
	return path
}
