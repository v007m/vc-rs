package vc

import "strings"

// lookupEnv is a variable of an environment list, the last one winning as exec does.
func lookupEnv(env []string, name string) string {
	found := ""
	for _, entry := range env {
		if key, value, ok := strings.Cut(entry, "="); ok && key == name {
			found = value
		}
	}
	return found
}

// vcBinary is the `vc` the sidecar runs: VIBRANIUM_BIN from its environment. The SDK never looks
// on PATH (D1082).
func vcBinary(env []string) (string, error) {
	if bin := lookupEnv(env, "VIBRANIUM_BIN"); bin != "" {
		return bin, nil
	}
	return "", &SidecarError{Message: "VIBRANIUM_BIN is not set: set it to the path of the vc binary " +
		"(the SDK never looks on PATH)"}
}
