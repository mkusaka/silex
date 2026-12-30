// Background reads must never launch a player or request Automation permission.
ObjC.import("AppKit");
ObjC.import("ApplicationServices");
function readPlayer(name, bundle) {
    try {
        const running = $.NSRunningApplication.runningApplicationsWithBundleIdentifier(bundle);
        if (!running.count) return null;
        const target = $.NSAppleEventDescriptor.descriptorWithBundleIdentifier(bundle);
        const wildcard = 0x2a2a2a2a;
        if ($.AEDeterminePermissionToAutomateTarget(target.aeDesc, wildcard, wildcard, false) !== 0) return null;
        const app = Application(bundle);
        if (!app.running()) return null;
        const state = app.playerState();
        if (state !== "playing" && state !== "paused") return null;
        const track = app.currentTrack();
        const duration = Math.round(track.duration() * (name === "Spotify" ? 1 : 1000));
        return {app:name, bundle:bundle, state:state, title:track.name(), artist:track.artist(),
                album:track.album(), position:Math.round(app.playerPosition() * 1000), duration:duration};
    } catch (_) { return null; }
}
const rows = [readPlayer("Music", "com.apple.Music"), readPlayer("Spotify", "com.spotify.client")].filter(Boolean);
JSON.stringify(rows.filter(function (r) { return r.state === "playing"; })[0] || rows[0] || {});
