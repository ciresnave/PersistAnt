// SPDX-License-Identifier: MIT OR Apache-2.0

// wrapcheck: a Go caller of persistant-c. It loads the library by path (no cgo, so no C compiler is needed on
// Windows), calls persistant_abi_version and exits 0 only if it equals the version the header declares.
//
//	go run . <path to persistant_c.dll> <expected ABI version>
package main

import (
	"fmt"
	"os"
	"strconv"
	"syscall"
)

func main() {
	if len(os.Args) > 1 && os.Args[1] == "rel" {
		os.Exit(rel(os.Args[2:]))
	}
	if len(os.Args) != 3 {
		fmt.Fprintln(os.Stderr, "usage: wrapcheck <persistant_c.dll> <expected ABI version>")
		os.Exit(2)
	}
	want, err := strconv.ParseUint(os.Args[2], 10, 32)
	if err != nil {
		fmt.Fprintln(os.Stderr, "expected version is not a number:", err)
		os.Exit(2)
	}
	dll := syscall.NewLazyDLL(os.Args[1])
	proc := dll.NewProc("persistant_abi_version")
	if err := proc.Find(); err != nil {
		fmt.Fprintln(os.Stderr, "persistant_abi_version not found:", err)
		os.Exit(1)
	}
	got, _, _ := proc.Call()
	fmt.Printf("go: library ABI version %d, header says %d\n", uint32(got), want)
	if uint32(got) != uint32(want) {
		os.Exit(1)
	}
}
