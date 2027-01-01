package vc

import "syscall"

// createNoWindow keeps the sidecar from opening a console window (CREATE_NO_WINDOW).
const createNoWindow = 0x08000000

func sidecarAttrs() *syscall.SysProcAttr {
	return &syscall.SysProcAttr{CreationFlags: createNoWindow}
}
