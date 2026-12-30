// This fixture calls only the pure parts of the bridge. Never instantiate COM.
public static class SilexAudioTests {
    public static string Run() {
        var a = new SilexAudio.Endpoint { ID = "a", Name = "same" };
        var b = new SilexAudio.Endpoint { ID = "b", Name = "same", Default = true };
        var list = new[] { a, b };
        if (SilexAudio.Choose(list, null) != "a" ||
            SilexAudio.Choose(list, "b") != "b") throw new System.Exception();
        a.Default = true;
        b.Default = false;
        if (SilexAudio.Choose(list, null) != "b") throw new System.Exception();
        int rejected = 0;
        try { SilexAudio.Choose(list, "missing"); }
        catch (System.InvalidOperationException) { rejected++; }
        try { SilexAudio.Choose(new[] { a }, null); }
        catch (System.InvalidOperationException) { rejected++; }
        try { SilexAudio.Choose(new SilexAudio.Endpoint[0], null); }
        catch (System.InvalidOperationException) { rejected++; }
        if (rejected != 3 || SilexAudio.Percent(0) != 0 ||
            SilexAudio.Percent(1) != 100 || SilexAudio.Percent(0.626f) != 63)
            throw new System.Exception();
        foreach (int failed in new[] { 0, 1 }) {
            int calls = 0;
            var state = SilexAudio.Inventory((flow, result) => {
                if (flow != calls++) throw new System.Exception();
                if (flow == failed) throw new System.Runtime.InteropServices.COMException();
                result.Devices.Add(list[flow]);
                if (flow == 0) result.Volume = 0;
                else result.Mic = false;
            });
            if (calls != 2 || state.Devices.Count != 1 ||
                state.Devices[0] != list[1 - failed]) throw new System.Exception();
            if (failed == 0 && (state.Volume.HasValue || state.Mic != false))
                throw new System.Exception();
            if (failed == 1 && (state.Volume != 0 || state.Mic.HasValue))
                throw new System.Exception();
        }
        bool unavailable = false;
        try {
            SilexAudio.Inventory((flow, result) => {
                throw new System.Runtime.InteropServices.COMException();
            });
        } catch (System.InvalidOperationException) { unavailable = true; }
        if (!unavailable) throw new System.Exception();
        return "ok";
    }
}
