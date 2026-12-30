using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Text;
using System.Text.RegularExpressions;

// Bind only the shell association interfaces used for enumeration and
// one-shot invocation. No command strings, registry writes or default changes.
public static class FileHandlers {
    [ComImport, Guid("973810ae-9599-4b88-9e4d-6ee98c9552da"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Handlers {
        [PreserveSig] int Next(uint count, [MarshalAs(UnmanagedType.Interface)] out Handler handler, out uint fetched);
    }
    [ComImport, Guid("f04061ac-1659-4a3f-a954-775aa57fc083"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Handler {
        [PreserveSig] int GetName([MarshalAs(UnmanagedType.LPWStr)] out string value);
        [PreserveSig] int GetUIName([MarshalAs(UnmanagedType.LPWStr)] out string value);
        void SkipIcon();
        void SkipRecommendation();
        void SkipDefault();
        [PreserveSig] int Invoke([MarshalAs(UnmanagedType.Interface)] IDataObject data);
    }
    [ComImport, Guid("36db0196-9665-46d1-9ba7-d3709eecf9ed"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Package {
        void SkipSet();
        [PreserveSig] int GetAppID([MarshalAs(UnmanagedType.LPWStr)] out string value);
    }
    [ComImport, Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface Item {
        [PreserveSig] int BindToHandler(IntPtr context, ref Guid handler, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IDataObject data);
    }
    [DllImport("shell32.dll", ExactSpelling=true, CharSet=CharSet.Unicode)]
    static extern int SHAssocEnumHandlers(string key, uint filter, out Handlers handlers);
    [DllImport("shell32.dll", ExactSpelling=true, CharSet=CharSet.Unicode)]
    static extern int SHCreateItemFromParsingName(string file, IntPtr context, ref Guid iid, out Item item);
    [DllImport("shlwapi.dll", ExactSpelling=true, CharSet=CharSet.Unicode)]
    static extern int AssocQueryStringW(uint flags, uint field, string key, string verb, StringBuilder value, ref uint size);

    static string Lookup(string key, uint field) {
        uint size = 4096;
        var result = new StringBuilder((int)size);
        return AssocQueryStringW(1024, field, key, null, result, ref size) == 0 ? result.ToString() : "";
    }
    internal static string PackageId(string value) {
        return !String.IsNullOrEmpty(value) && value.Length <= 255 &&
            Regex.IsMatch(value, @"\A[A-Za-z0-9._-]+![A-Za-z0-9._-]+\z") ?
            @"shell:AppsFolder\" + value : null;
    }
    internal static string Key(string file, bool folder) {
        if (folder) return "Folder";
        string name = Path.GetFileName(file);
        int dot = name.LastIndexOf('.');
        if (dot <= 0 || dot == name.Length-1) return ".";
        if (name.Length-dot >= 64) throw new ArgumentException();
        return name.Substring(dot);
    }
    static void Open(string file, Handler handler) {
        Guid itemId = typeof(Item).GUID;
        Guid binding = new Guid("b8c0bd9f-ed24-455c-83e6-d5390c4fe8c4");
        Guid dataId = typeof(IDataObject).GUID;
        Item item;
        IDataObject data;
        if (SHCreateItemFromParsingName(file, IntPtr.Zero, ref itemId, out item) != 0 ||
            item.BindToHandler(IntPtr.Zero, ref binding, ref dataId, out data) != 0 ||
            handler.Invoke(data) != 0) throw new InvalidOperationException();
    }
    internal sealed class Row {
        public string Id, Name;
        public bool Primary;
        public Action Invoke;
        public Row(string id, string name, bool primary, Action invoke) {
            Id=id; Name=name; Primary=primary; Invoke=invoke;
        }
    }
    static IEnumerable<Row> Read(string file, string key) {
        string primary = PackageId(Lookup(key,21)) ?? Lookup(key,2);
        bool recommended = false;
        foreach (uint filter in new uint[] {1,0}) {
            Handlers handlers;
            if (SHAssocEnumHandlers(key, filter, out handlers) != 0 || handlers == null) continue;
            for (int i=0; i<128; i++) {
                uint count;
                Handler handler;
                if (handlers.Next(1,out handler,out count)!=0 || count!=1 || handler==null) break;
                string name, path, app;
                if (handler.GetUIName(out name)!=0 || String.IsNullOrWhiteSpace(name)) continue;
                Package packaged = handler as Package;
                string id = packaged!=null && packaged.GetAppID(out app)==0 ? PackageId(app) : null;
                if (id==null) {
                    if (handler.GetName(out path)!=0 || String.IsNullOrWhiteSpace(path) ||
                        !Regex.IsMatch(path,@"\A[A-Za-z]:\\") || !path.EndsWith(".exe",StringComparison.OrdinalIgnoreCase) ||
                        path.EndsWith(@"\ApplicationFrameHost.exe",StringComparison.OrdinalIgnoreCase) || !File.Exists(path)) continue;
                    id=path;
                }
                bool isDefault = String.Equals(primary,id,StringComparison.OrdinalIgnoreCase);
                if (filter==1) recommended=true;
                if (filter==0 && recommended && !isDefault) continue;
                Handler target=handler;
                yield return new Row(id,name,isDefault,delegate { Open(file,target); });
            }
        }
    }
    internal static string Choose(IEnumerable<Row> rows,string selection) {
        var seen = new Dictionary<string,bool>(StringComparer.OrdinalIgnoreCase);
        var output = new StringBuilder();
        foreach (Row row in rows) {
            if (Regex.IsMatch(row.Id+row.Name, @"[\x00-\x1f\x7f]") || seen.ContainsKey(row.Id)) continue;
            seen.Add(row.Id,true);
            if (!String.IsNullOrEmpty(selection)) {
                if (!String.Equals(selection,row.Id,StringComparison.OrdinalIgnoreCase)) continue;
                row.Invoke();
                return "ok";
            }
            output.Append(row.Primary ? "1\t" : "0\t").Append(row.Name).Append('\t').AppendLine(row.Id);
        }
        if (!String.IsNullOrEmpty(selection)) throw new InvalidOperationException();
        return output.ToString();
    }
    public static string Run(string file,string selection) {
        bool folder = Directory.Exists(file);
        if (!folder && !File.Exists(file)) throw new FileNotFoundException();
        return Choose(Read(file,Key(file,folder)),selection);
    }
}
