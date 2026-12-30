// Node VM fixture. All workspace objects and quit responses are synthetic.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("./quit_mac.js"), "utf8");
const all = ["all", "0", "11"];
const others = ["others", "42", "11"];
function run(rows, argv = all) {
    const calls = [];
    const apps = rows.map(row => {
        const path = row.path || "/Applications/Fixture.app";
        const app = {
            activationPolicy: 0, isTerminated: false, isFinishedLaunching: true, isHidden: false,
            localizedName: "Fixture", bundleIdentifier: "example.fixture",
            bundleURL: {path, URLByResolvingSymlinksInPath: {path: row.canonical || path}},
            processIdentifier: row.id, ...row,
            get terminate() {
                calls.push(row.id);
                if (row.error) throw Error("synthetic refusal");
                if (row.onRequest) row.onRequest(apps);
                return !row.refuse;
            }
        };
        return app;
    });
    const summary = vm.runInNewContext(source + "\nrun(argv)", {
        argv,
        ObjC: {import: name => assert.equal(name, "AppKit"), unwrap: value => value},
        $: {
            NSProcessInfo: {processInfo: {processIdentifier: 12}},
            NSWorkspace: {sharedWorkspace: {runningApplications: {
                count: apps.length, objectAtIndex: index => apps[index]
            }}}
        }
    });
    assert.match(summary, /^\d+ \d+ \d+$/);
    return {summary, calls};
}

assert.deepEqual(run([{id: 11}, {id: 12}, {id: 13}, {id: 13}, {id: 14, refuse: true}, {id: 15, error: true}]),
    {summary: "1 3 2", calls: [13, 14, 15]});
assert.deepEqual(run([{id: 13}, {id: 42}, {id: 14}], others),
    {summary: "2 1 0", calls: [13, 14]});
for (const args of [others, ["others", "0", "11"], ["others", "12", "11"], ["others", "11", "11"],
    ["others", "-2", "11"], ["all", "42", "11"], ["all", "0", ""], ["all", "0", "3e4"], ["bad", "0", "11"], []]) {
    assert.deepEqual(run([{id: 13}], args), {summary: "0 0 1", calls: []});
}
assert.deepEqual(run([{id: 13}, {id: 42, isTerminated: true}], others), {summary: "0 0 1", calls: []});
assert.deepEqual(run([{id: 13, onRequest: apps => { apps[1].isTerminated = true; }}, {id: 42}, {id: 14}], others),
    {summary: "1 1 1", calls: [13]});

const protectedApps = [
    {activationPolicy: 1}, {activationPolicy: 2}, {isHidden: true}, {isFinishedLaunching: false},
    {isTerminated: true}, {localizedName: ""}, {bundleIdentifier: null},
    {bundleIdentifier: "COM.APPLE.FINDER"}, {bundleIdentifier: "com.apple.securityagent"},
    {bundleIdentifier: "anomaly.switchblade.dev"}, {bundleIdentifier: "com.kitlangton.switchblade"},
    {bundleIdentifier: "io.github.mkusaka.silex.helper"}, {localizedName: " Silex "},
    {localizedName: "Control Center"}, {path: "/Applications/Dock.app/"},
    {canonical: "/Applications/Switchblade Dev.app"},
    {path: "/Applications/Fixture.app/Contents/Helper.app"},
    {canonical: "/Library/LoginItems/Fixture.app"},
    {path: "/System/Library/CoreServices/Fixture.app"}
].map((app, index) => ({id: 100 + index, ...app}));
assert.deepEqual(run(protectedApps), {summary: "0 " + protectedApps.length + " 0", calls: []});
assert.deepEqual(run([{id: 99, path: "/System/Library/CoreServices/Applications/Fixture.app"}]),
    {summary: "1 0 0", calls: [99]});
console.log("macOS graceful quit mock passed");
