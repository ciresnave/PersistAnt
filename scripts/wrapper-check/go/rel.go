// SPDX-License-Identifier: MIT OR Apache-2.0

package main

import (
	"fmt"
	"os"
	"strconv"
	"strings"
	"syscall"
	"unsafe"
)

// value is persistant_value (crates/persistant-c/include/persistant.h) as the C compiler lays it out on a 64-bit
// target: int kind, bool, int64, double, pointer, size_t.
type value struct {
	Kind    int32
	Boolean uint8
	_       [3]byte
	Integer int64
	Number  float64
	Data    uintptr
	Len     uintptr
}

const (
	valueInt  = 2
	valueText = 4
)

type lib struct{ dll *syscall.LazyDLL }

func (l lib) call(name string, args ...uintptr) uintptr {
	p := l.dll.NewProc(name)
	if err := p.Find(); err != nil {
		fmt.Fprintln(os.Stderr, name, "not found:", err)
		os.Exit(1)
	}
	r, _, _ := p.Call(args...)
	return r
}

// cstr reads a NUL-terminated string the library returned.
func cstr(p uintptr) string {
	var b []byte
	for i := uintptr(0); ; i++ {
		c := *(*byte)(unsafe.Pointer(p + i))
		if c == 0 {
			return string(b)
		}
		b = append(b, c)
	}
}

func z(s string) *byte {
	b, err := syscall.BytePtrFromString(s)
	if err != nil {
		panic(err)
	}
	return b
}

// rel: open a SQLite database through persistant-c, create a table, insert a row with two parameters, read it back.
//
//	wrapcheck rel <persistant_c.dll> <new database file> <expected id>
//
// Exit 0 only if the id read back equals the expected one and the text is what was written.
func rel(args []string) int {
	if len(args) != 3 {
		fmt.Fprintln(os.Stderr, "usage: wrapcheck rel <persistant_c.dll> <new database file> <expected id>")
		return 2
	}
	want, err := strconv.ParseInt(args[2], 10, 64)
	if err != nil {
		fmt.Fprintln(os.Stderr, "expected id is not a number:", err)
		return 2
	}
	l := lib{syscall.NewLazyDLL(args[0])}
	var errp uintptr
	fail := func(what string, status uintptr) int {
		msg := ""
		if errp != 0 {
			msg = cstr(errp)
		}
		fmt.Fprintf(os.Stderr, "go rel: %s: status %d: %s\n", what, status, msg)
		return 1
	}
	path := strings.ReplaceAll(args[1], `\`, "/")
	options := `{"backend":"sqlite","needs":["rel.values","rel.transaction"],"durability":"process","path":"` + path + `"}`
	var rel uintptr
	if s := l.call("persistant_rel_open", uintptr(unsafe.Pointer(z(options))), uintptr(unsafe.Pointer(&rel)), uintptr(unsafe.Pointer(&errp))); s != 0 {
		return fail("open", s)
	}
	defer l.call("persistant_rel_close", rel)

	var dialect uintptr
	if s := l.call("persistant_rel_dialect", rel, uintptr(unsafe.Pointer(&dialect)), uintptr(unsafe.Pointer(&errp))); s != 0 {
		return fail("dialect", s)
	}
	if d := cstr(dialect); d != "sqlite" {
		fmt.Fprintln(os.Stderr, "go rel: dialect is", d)
		return 1
	}
	l.call("persistant_string_free", dialect)

	exec := func(sql string, params []value) int {
		var p uintptr
		if len(params) > 0 {
			p = uintptr(unsafe.Pointer(&params[0]))
		}
		if s := l.call("persistant_rel_execute", rel, uintptr(unsafe.Pointer(z(sql))), p, uintptr(len(params)), 0, uintptr(unsafe.Pointer(&errp))); s != 0 {
			return int(fail(sql, s))
		}
		return 0
	}
	if c := exec("CREATE TABLE wrapcheck (id integer PRIMARY KEY, name)", nil); c != 0 {
		return c
	}
	text := []byte("h\xc3\xa9llo")
	if c := exec("INSERT INTO wrapcheck VALUES ($1, $2)", []value{
		{Kind: valueInt, Integer: 42},
		{Kind: valueText, Data: uintptr(unsafe.Pointer(&text[0])), Len: uintptr(len(text))},
	}); c != 0 {
		return c
	}
	var rows uintptr
	if s := l.call("persistant_rel_query", rel, uintptr(unsafe.Pointer(z("SELECT id, name FROM wrapcheck"))), 0, 0, uintptr(unsafe.Pointer(&rows)), uintptr(unsafe.Pointer(&errp))); s != 0 {
		return fail("query", s)
	}
	defer l.call("persistant_rows_free", rows)
	if n := l.call("persistant_rows_count", rows); n != 1 {
		fmt.Fprintln(os.Stderr, "go rel: rows:", n)
		return 1
	}
	var id, name value
	if s := l.call("persistant_rows_value", rows, 0, 0, uintptr(unsafe.Pointer(&id)), uintptr(unsafe.Pointer(&errp))); s != 0 {
		return fail("value 0", s)
	}
	if s := l.call("persistant_rows_value", rows, 0, 1, uintptr(unsafe.Pointer(&name)), uintptr(unsafe.Pointer(&errp))); s != 0 {
		return fail("value 1", s)
	}
	got := string(unsafe.Slice((*byte)(unsafe.Pointer(name.Data)), name.Len))
	fmt.Printf("go rel: id %d (kind %d), name %q (kind %d); expected id %d\n", id.Integer, id.Kind, got, name.Kind, want)
	if id.Kind != valueInt || id.Integer != want || name.Kind != valueText || got != string(text) {
		return 1
	}
	return 0
}
