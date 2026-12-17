// SPDX-License-Identifier: MIT OR Apache-2.0
// wrapcheck: a .NET caller of persistant-c. It loads the library by path, calls persistant_abi_version through a
// function pointer (DllImport takes a name, not a path) and exits 0 only if it equals the version the header declares.
//
//   dotnet run -- <path to persistant_c.dll> <expected ABI version>
using System;
using System.Runtime.InteropServices;

if (args.Length > 0 && args[0] == "rel") return Rel.Run(args[1..]);

if (args.Length != 2 || !uint.TryParse(args[1], out var want))
{
    Console.Error.WriteLine("usage: wrapcheck <persistant_c.dll> <expected ABI version>");
    return 2;
}
var lib = NativeLibrary.Load(args[0]);
if (!NativeLibrary.TryGetExport(lib, "persistant_abi_version", out var fn))
{
    Console.Error.WriteLine("persistant_abi_version not found");
    return 1;
}
unsafe
{
    var got = ((delegate* unmanaged[Cdecl]<uint>)fn)();
    Console.WriteLine($"dotnet: library ABI version {got}, header says {want}");
    return got == want ? 0 : 1;
}
