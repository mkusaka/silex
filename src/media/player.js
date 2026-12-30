// Explicit actions only. Check running applications before creating a script
// target and never retry a transport request on a different player.
ObjC.import("AppKit");
function selectPlayer(preferred) {
    let best = null;
    let score = -1;
    for (const bundle of ["com.apple.Music", "com.spotify.client"]) {
        if (preferred && bundle !== preferred) continue;
        try {
            if (!$.NSRunningApplication.runningApplicationsWithBundleIdentifier(bundle).count) continue;
            const app = Application(bundle);
            if (!app.running()) continue;
            const state = app.playerState();
            const rank = state === "playing" || state === "fast forwarding" ||
                state === "rewinding" ? 2 : state === "paused" ? 1 : 0;
            if (preferred && !rank) continue;
            if (rank > score) {
                best = app;
                score = rank;
            }
            if (score === 2) break;
        } catch (_) {}
    }
    if (!best) throw Error("No matching player");
    return best;
}
