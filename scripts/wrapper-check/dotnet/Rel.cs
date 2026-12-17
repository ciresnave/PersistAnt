// SPDX-License-Identifier: MIT OR Apache-2.0
// The relational calls of persistant-c from .NET: open a SQLite database, create a table, insert a row with two
// parameters, read it back. `wrapcheck rel <persistant_c.dll> <new database file> <expected id>`: exit 0 only if
// the id read back equals the expected one and the text is what was written.
using System;
using System.Runtime.InteropServices;
using System.Text;

[StructLayout(LayoutKind.Sequential)]
struct PValue // persistant_value, as the C compiler lays it out on a 64-bit target
{
    public int Kind;
    public byte Boolean;
    public long Integer;
    public double Number;
    public IntPtr Data;
    public UIntPtr Len;
}

static unsafe class Rel
{
    const int ValueInt = 2, ValueText = 4;

    public static int Run(string[] a)
    {
        if (a.Length != 3 || !long.TryParse(a[2], out var want))
        {
            Console.Error.WriteLine("usage: wrapcheck rel <persistant_c.dll> <new database file> <expected id>");
            return 2;
        }
        var lib = NativeLibrary.Load(a[0]);
        IntPtr Fn(string n) => NativeLibrary.GetExport(lib, n);
        var open = (delegate* unmanaged[Cdecl]<byte*, IntPtr*, IntPtr*, int>)Fn("persistant_rel_open");
        var close = (delegate* unmanaged[Cdecl]<IntPtr, void>)Fn("persistant_rel_close");
        var dialectFn = (delegate* unmanaged[Cdecl]<IntPtr, IntPtr*, IntPtr*, int>)Fn("persistant_rel_dialect");
        var execute = (delegate* unmanaged[Cdecl]<IntPtr, byte*, PValue*, nuint, ulong*, IntPtr*, int>)Fn("persistant_rel_execute");
        var query = (delegate* unmanaged[Cdecl]<IntPtr, byte*, PValue*, nuint, IntPtr*, IntPtr*, int>)Fn("persistant_rel_query");
        var count = (delegate* unmanaged[Cdecl]<IntPtr, nuint>)Fn("persistant_rows_count");
        var rowValue = (delegate* unmanaged[Cdecl]<IntPtr, nuint, nuint, PValue*, IntPtr*, int>)Fn("persistant_rows_value");
        var rowsFree = (delegate* unmanaged[Cdecl]<IntPtr, void>)Fn("persistant_rows_free");
        var stringFree = (delegate* unmanaged[Cdecl]<IntPtr, void>)Fn("persistant_string_free");

        // Out-parameter slots in unmanaged memory: a local function cannot capture a local whose address is taken.
        var slots = (IntPtr*)Marshal.AllocHGlobal(2 * sizeof(IntPtr));
        slots[0] = IntPtr.Zero; slots[1] = IntPtr.Zero;
        var err = slots;      // char *error
        var relSlot = slots + 1; // persistant_rel *
        int Fail(string what, int status)
        {
            Console.Error.WriteLine($"dotnet rel: {what}: status {status}: {(*err == IntPtr.Zero ? "" : Marshal.PtrToStringUTF8(*err))}");
            return 1;
        }
        byte[] Z(string s) => Encoding.UTF8.GetBytes(s + "\0");

        var options = Z("{\"backend\":\"sqlite\",\"needs\":[\"rel.values\",\"rel.transaction\"],\"durability\":\"process\",\"path\":\"" + a[1].Replace('\\', '/') + "\"}");
        fixed (byte* o = options)
        {
            var s = open(o, relSlot, err);
            if (s != 0) return Fail("open", s);
        }
        var rel = *relSlot;
        try
        {
            IntPtr dialect;
            var ds = dialectFn(rel, &dialect, err);
            if (ds != 0) return Fail("dialect", ds);
            var d = Marshal.PtrToStringUTF8(dialect);
            stringFree(dialect);
            if (d != "sqlite") { Console.Error.WriteLine($"dotnet rel: dialect is {d}"); return 1; }

            int Exec(string sql, PValue[] ps)
            {
                fixed (byte* q = Z(sql))
                fixed (PValue* p = ps)
                {
                    var s = execute(rel, q, ps.Length == 0 ? null : p, (nuint)ps.Length, null, err);
                    return s == 0 ? 0 : Fail(sql, s);
                }
            }
            var c = Exec("CREATE TABLE wrapcheck (id integer PRIMARY KEY, name)", Array.Empty<PValue>());
            if (c != 0) return c;
            var text = Encoding.UTF8.GetBytes("h\u00e9llo");
            fixed (byte* t = text)
            {
                c = Exec("INSERT INTO wrapcheck VALUES ($1, $2)", new[]
                {
                    new PValue { Kind = ValueInt, Integer = 42 },
                    new PValue { Kind = ValueText, Data = (IntPtr)t, Len = (UIntPtr)(uint)text.Length },
                });
            }
            if (c != 0) return c;
            IntPtr rows;
            fixed (byte* q = Z("SELECT id, name FROM wrapcheck"))
            {
                var s = query(rel, q, null, 0, &rows, err);
                if (s != 0) return Fail("query", s);
            }
            try
            {
                if (count(rows) != 1) { Console.Error.WriteLine($"dotnet rel: rows: {count(rows)}"); return 1; }
                PValue id, name;
                var s0 = rowValue(rows, 0, 0, &id, err);
                if (s0 != 0) return Fail("value 0", s0);
                var s1 = rowValue(rows, 0, 1, &name, err);
                if (s1 != 0) return Fail("value 1", s1);
                var got = Encoding.UTF8.GetString((byte*)name.Data, (int)name.Len);
                Console.WriteLine($"dotnet rel: id {id.Integer} (kind {id.Kind}), name \"{got}\" (kind {name.Kind}); expected id {want}");
                return id.Kind == ValueInt && id.Integer == want && name.Kind == ValueText && got == "h\u00e9llo" ? 0 : 1;
            }
            finally { rowsFree(rows); }
        }
        finally { close(rel); }
    }
}
