//go:build !windows

package vc

import "syscall"

func sidecarAttrs() *syscall.SysProcAttr { return nil }
