// Standalone JXA fixture. No OS automation APIs are available in this context.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const script = fs.readFileSync(require.resolve("./snapshot.js"), "utf8");
function read(states, {allowed = true, browser, url} = {}) {
    const launched = [];
    const result = vm.runInNewContext(script, {
        ObjC: {import() {}},
        $: {
            NSRunningApplication: {runningApplicationsWithBundleIdentifier: bundle => ({
                count: Number(bundle in states || bundle === browser),
            })},
            NSAppleEventDescriptor: {descriptorWithBundleIdentifier: id => ({aeDesc: id})},
            AEDeterminePermissionToAutomateTarget: (id, x, y, ask) => {
                assert.equal(ask, false);
                return allowed ? 0 : -1;
            },
        },
        Application: bundle => {
            launched.push(bundle);
            assert.ok(bundle in states || bundle === browser);
            const tab = {url: () => url, title: () => "Example - YouTube", name: () => "Safari title"};
            return {
                running: () => true,
                windows: () => [{currentTab: tab, activeTab: tab}],
                playerState: () => states[bundle],
                playerPosition: () => 7.5,
                currentTrack: () => ({
                    name: () => "Track", artist: () => "Artist", album: () => "Album",
                    duration: () => bundle === "com.apple.Music" ? 258 : 240000,
                }),
            };
        },
    });
    if (!allowed || (!browser && !Object.keys(states).length)) assert.equal(launched.length, 0);
    if (url) assert.ok(!result.includes(url));
    return JSON.parse(result);
}

const music = "com.apple.Music", spotify = "com.spotify.client";
const browser = "com.google.Chrome";
const url = "https://www.youtube.com/watch?v=example";
assert.deepEqual(read({}), {});
assert.deepEqual(read({[music]: "playing"}, {browser, url, allowed:false}), {});
const preferred = read({[music]: "paused", [spotify]: "playing"}, {browser, url});
assert.equal(preferred.app, "Spotify");
assert.equal(preferred.duration, 240000);
assert.equal(preferred.position, 7500);
assert.equal(read({[music]: "playing", [spotify]: "playing"}).duration, 258000);
assert.equal(read({}, {browser, url}).title, "Example");
assert.equal(read({}, {browser:"com.apple.Safari", url:"https://open.spotify.com/track/x"}).title, "Safari title");
for (const invalid of ["https://youtube.com.evil.invalid/watch", "https://youtube.com@evil.invalid/watch",
                       "https://example.invalid/?url=" + url, "http://youtube.com/watch", "https://youtube.com/watchers"]) {
    assert.deepEqual(read({}, {browser, url:invalid}), {});
}
console.log("Mock media permission, player preference, duration and browser checks passed");

const playerScript = fs.readFileSync(require.resolve("./player.js"), "utf8");
function dispatch(states, preferred, fail = false) {
    const sent = [];
    const context = {
        ObjC: {import() {}},
        $: {NSRunningApplication: {runningApplicationsWithBundleIdentifier: bundle => ({
            count: Number(bundle in states),
        })}},
        preferred,
        Application: bundle => {
            assert.ok(bundle in states);
            return {
                running: () => true,
                playerState: () => {
                    if (states[bundle] === "denied") throw Error("denied");
                    return states[bundle];
                },
                play: () => {
                    sent.push(bundle);
                    if (fail) throw Error("unknown delivery");
                },
            };
        },
    };
    try {
        vm.runInNewContext(playerScript + "\nselectPlayer(preferred).play();", context);
    } catch (e) {
        assert.match(e.message, /No matching player|unknown delivery/);
    }
    return sent;
}
const paused = {[music]:"paused", [spotify]:"playing"};
assert.deepEqual(dispatch(paused, null), [spotify]);
assert.deepEqual(dispatch(paused, music), [music]);
assert.deepEqual(dispatch(paused, music, true), [music]);
assert.deepEqual(dispatch({[music]:"denied",[spotify]:"playing"}, null), [spotify]);
assert.deepEqual(dispatch({[music]:"stopped",[spotify]:"paused"}, null), [spotify]);
assert.deepEqual(dispatch({[music]:"stopped",[spotify]:"paused"}, music), []);
assert.deepEqual(dispatch({[music]:"playing"}, spotify), []);
assert.deepEqual(dispatch({[music]:"playing"}, browser), []);
assert.equal(read({[music]:"rewinding"}).state, "playing");
console.log("Mock displayed-player and single-delivery checks passed");
