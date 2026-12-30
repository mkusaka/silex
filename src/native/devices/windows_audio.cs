// Loaded by the built-in Windows PowerShell compiler in a short-lived process.
// Keep method order aligned with Windows Core Audio. Unused slots are never called.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class SilexAudio {
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
    class Enumerator {}

    [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IEndpoints {
        void List(int flow, uint mask, out IDevices devices);
        void Default(int flow, int role, out IDevice device);
    }
    [ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevices {
        void GetCount(out uint count);
        void Item(uint index, out IDevice device);
    }
    [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDevice {
        void Activate(ref Guid iid, uint context, IntPtr options, out IVolume volume);
        void OpenPropertyStore(uint mode, out IProperties store);
        void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
    }
    [StructLayout(LayoutKind.Sequential)]
    struct PropertyKey {
        public Guid Format;
        public uint Id;
    }
    [StructLayout(LayoutKind.Explicit, Size = 24)]
    struct PropertyValue {
        [FieldOffset(0)] public ushort Type;
        [FieldOffset(8)] public IntPtr Pointer;
    }
    [DllImport("ole32.dll")]
    static extern int PropVariantClear(ref PropertyValue value);

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IProperties {
        void GetCount();
        void GetAt();
        void GetValue(ref PropertyKey key, out PropertyValue value);
    }
    [ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IVolume {
        void Register();
        void Unregister();
        void ChannelCount();
        void SetLevel();
        void SetScalar(float value, IntPtr context);
        void GetLevel();
        void GetScalar(out float value);
        void SetChannelLevel();
        void SetChannelScalar();
        void GetChannelLevel();
        void GetChannelScalar();
        void SetMute([MarshalAs(UnmanagedType.Bool)] bool value, IntPtr context);
        void GetMute([MarshalAs(UnmanagedType.Bool)] out bool value);
    }

    // The two policy interfaces differ by one slot before SetDefaultEndpoint.
    [ComImport, Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9")]
    class Policy {}
    [ComImport, Guid("F8679F50-525A-4293-8B1A-B9ECCB56D43C"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPolicy {
        void Mix(); void Format(); void ResetFormat(); void SetFormat();
        void Period(); void SetPeriod(); void Share(); void SetShare();
        void Property(); void SetProperty();
        void SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role);
    }
    [ComImport, Guid("294935CE-F637-4E7C-A41B-AB255460B862")]
    class VistaPolicy {}
    [ComImport, Guid("568B9108-44BF-40B4-9006-86AFE5B5A620"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IVistaPolicy {
        void Mix(); void Format(); void SetFormat();
        void Period(); void SetPeriod(); void Share(); void SetShare();
        void Property(); void SetProperty();
        void SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role);
    }

    public sealed class Endpoint {
        public string ID, Name, Type, Bus;
        public bool Default;
    }
    public sealed class State {
        public readonly List<Endpoint> Devices = new List<Endpoint>();
        public int? Volume;
        public bool? Muted, Mic;
    }

    static string Property(IDevice device, uint index, string fallback) {
        IProperties store;
        device.OpenPropertyStore(0, out store);
        var key = new PropertyKey {
            Format = new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"), Id = index
        };
        PropertyValue value;
        store.GetValue(ref key, out value);
        try {
            string text = value.Type == 31 ? Marshal.PtrToStringUni(value.Pointer) : null;
            return String.IsNullOrWhiteSpace(text) ? fallback : text;
        } finally {
            PropVariantClear(ref value);
        }
    }

    static IVolume Control(IDevice device) {
        Guid iid = typeof(IVolume).GUID;
        IVolume volume;
        device.Activate(ref iid, 23, IntPtr.Zero, out volume);
        return volume;
    }

    public static int Percent(float scalar) {
        if (!(scalar >= 0 && scalar <= 1)) throw new ArgumentOutOfRangeException();
        return (int)(scalar * 100 + 0.5f);
    }

    static void Collect(IEndpoints endpoints, int flow, State result) {
        string current = null;
        IDevice device;
        try {
            endpoints.Default(flow, 0, out device);
            device.GetId(out current);
            var volume = Control(device);
            if (flow == 0) {
                try {
                    float level;
                    volume.GetScalar(out level);
                    result.Volume = Percent(level);
                } catch (COMException) {}
            }
            bool muted;
            volume.GetMute(out muted);
            if (flow == 0) result.Muted = muted;
            else result.Mic = muted;
        } catch (COMException) {
            // A direction may have no default or no accessible volume interface.
        }
        IDevices devices;
        endpoints.List(flow, 1, out devices);
        uint count;
        devices.GetCount(out count);
        for (uint i = 0; i < count; i++) {
            try {
                string id;
                devices.Item(i, out device);
                device.GetId(out id);
                string name, bus;
                try { name = Property(device, 14, id); }
                catch (COMException) { name = id; }
                try { bus = Property(device, 24, ""); }
                catch (COMException) { bus = ""; }
                result.Devices.Add(new Endpoint {
                    ID = id, Name = name, Bus = bus, Default = id == current,
                    Type = flow == 0 ? "Playback" : "Recording"
                });
            } catch (COMException) {
                // An endpoint can disappear between enumeration and GetId.
            }
        }
    }

    public static State Snapshot() {
        var endpoints = (IEndpoints)new Enumerator();
        return Inventory((flow, state) => Collect(endpoints, flow, state));
    }

    // A failed endpoint list or count must not hide the opposite direction.
    // Only discovery tolerates partial results. Switch still calls Collect directly.
    internal static State Inventory(Action<int, State> collect) {
        var result = new State();
        COMException failure = null;
        for (int flow = 0; flow < 2; flow++) {
            try { collect(flow, result); }
            catch (COMException error) { failure = error; }
        }
        if (failure != null && result.Devices.Count == 0 &&
            !result.Volume.HasValue && !result.Muted.HasValue && !result.Mic.HasValue)
            throw new InvalidOperationException("No audio endpoints could be read", failure);
        return result;
    }

    // Null selects cycle mode. An explicit target must still be active in
    // the requested direction. Display names never participate in routing.
    public static string Choose(Endpoint[] devices, string target) {
        int next = 0;
        for (int i = 0; i < devices.Length; i++) {
            if (target != null && devices[i].ID == target) return target;
            if (devices[i].Default) next = (i + 1) % devices.Length;
        }
        if (target != null || devices.Length < 2) throw new InvalidOperationException();
        return devices[next].ID;
    }

    public static void Cycle(bool input) {
        Select(input, null);
    }

    public static void Switch(bool input, string target) {
        if (String.IsNullOrEmpty(target)) throw new ArgumentException();
        Select(input, target);
    }

    static void Select(bool input, string target) {
        var state = new State();
        Collect((IEndpoints)new Enumerator(), input ? 1 : 0, state);
        string id = Choose(state.Devices.ToArray(), target);
        IPolicy policy;
        try { policy = (IPolicy)new Policy(); }
        catch (COMException) { policy = null; }
        catch (InvalidCastException) { policy = null; }
        if (policy != null) {
            for (int role = 0; role < 3; role++) policy.SetDefaultEndpoint(id, role);
        } else {
            var vista = (IVistaPolicy)new VistaPolicy();
            for (int role = 0; role < 3; role++) vista.SetDefaultEndpoint(id, role);
        }
    }

    static IVolume DefaultControl(int flow) {
        IDevice device;
        ((IEndpoints)new Enumerator()).Default(flow, 0, out device);
        return Control(device);
    }

    public static void SetVolume(int percent) {
        if (percent < 0 || percent > 100) throw new ArgumentOutOfRangeException();
        var output = DefaultControl(0);
        output.SetScalar(percent / 100f, IntPtr.Zero);
        if (percent > 0) output.SetMute(false, IntPtr.Zero);
    }

    public static void ToggleMicrophone() {
        var input = DefaultControl(1);
        bool muted;
        input.GetMute(out muted);
        input.SetMute(!muted, IntPtr.Zero);
    }
}
