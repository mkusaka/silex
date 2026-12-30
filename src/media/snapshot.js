// Background reads must never launch an app or request Automation permission.
ObjC.import("AppKit");
ObjC.import("ApplicationServices");

function authorized(bundle) {
    const running = $.NSRunningApplication.runningApplicationsWithBundleIdentifier(bundle);
    if (!running.count) return null;
    const target = $.NSAppleEventDescriptor.descriptorWithBundleIdentifier(bundle);
    const wildcard = 0x2a2a2a2a;
    if ($.AEDeterminePermissionToAutomateTarget(target.aeDesc, wildcard, wildcard, false) !== 0) return null;
    const app = Application(bundle);
    return app.running() ? app : null;
}

function readPlayer(name, bundle) {
    try {
        const app = authorized(bundle);
        if (!app) return null;
        const raw = app.playerState();
        const state = raw === "fast forwarding" || raw === "rewinding" ? "playing" : raw;
        if (state !== "playing" && state !== "paused") return null;
        const track = app.currentTrack();
        const duration = Math.round(track.duration() * (name === "Spotify" ? 1 : 1000));
        return {app:name, bundle:bundle, state:state, title:track.name(), artist:track.artist(),
                album:track.album(), position:Math.round(app.playerPosition() * 1000), duration:duration};
    } catch (_) { return null; }
}

// Ask Music for its embedded image only. Never resolve a remote artwork URL.
function musicArtwork() {
    try {
        ObjC.import("ImageIO");
        const script = $.NSAppleScript.alloc.initWithSource(
            'with timeout of 1 second\ntell application id "com.apple.Music"\n' +
            'if it is running then return raw data of artwork 1 of current track\nend tell\nend timeout');
        const data = script.executeAndReturnError(null).data;
        if (!(data.length > 0 && data.length <= 4194304)) return null;
        const source = $.CGImageSourceCreateWithData(data, null);
        const options = $({kCGImageSourceCreateThumbnailFromImageAlways:true,
                           kCGImageSourceThumbnailMaxPixelSize:64,
                           kCGImageSourceCreateThumbnailWithTransform:true});
        const image = $.CGImageSourceCreateThumbnailAtIndex(source, 0, options);
        const rep = $.NSBitmapImageRep.alloc.initWithCGImage(image);
        const png = rep.representationUsingTypeProperties(4, $({}));
        if (png.length <= 32768) return ObjC.unwrap(png.base64EncodedStringWithOptions(0));
    } catch (_) {}
    return null;
}

function readTab(name, bundle) {
    try {
        const app = authorized(bundle);
        if (!app) return null;
        const win = app.windows()[0];
        const safari = name === "Safari";
        const tab = safari ? win.currentTab : win.activeTab;
        const url = tab.url();
        if (!/^https:\/\/(?:(?:(?:www|m)\.)?youtube\.com\/watch(?:[?#]|$)|(?:music\.youtube\.com|open\.spotify\.com|(?:www\.)?soundcloud\.com)\/)/i.test(url)) return null;
        const title = (safari ? tab.name() : tab.title()).trim().replace(/ - YouTube$/i, "");
        if (title) return {app:name, bundle:bundle, state:"playing", title:title};
    } catch (_) {}
    return null;
}

const rows = [readPlayer("Music", "com.apple.Music"), readPlayer("Spotify", "com.spotify.client")].filter(Boolean);
const track = rows.filter(function (r) { return r.state === "playing"; })[0] || rows[0];
if (track && track.app === "Music") track.artwork = musicArtwork();
JSON.stringify(track || readTab("Brave", "com.brave.Browser") ||
               readTab("Chrome", "com.google.Chrome") || readTab("Safari", "com.apple.Safari") || {});
