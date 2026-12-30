const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const helpers = fs.readFileSync(require.resolve("./quit_mac.js"), "utf8").split("function run(argv)")[0];
const script = helpers + "\n" + fs.readFileSync(require.resolve("./front_mac.js"), "utf8");
const application = helpers + "\n" + fs.readFileSync(require.resolve("./application_mac.js"), "utf8");
const hide = ["hide-others","42","99","100000"];
const restart = ["restart-frontmost","42","99","100000"];
const unhide = ["unhide-all","0","99","0"];

function run(argv, rows, options = {}) {
    const calls = [];
    let wait = 0;
    const defaults = id => "example.app" + id;
    const apps = rows.map(row => {
        const path = row.path || "/Applications/Example.app";
        return {
            activationPolicy: 0, processIdentifier: row.id, isHidden: false,
            isTerminated: false, isFinishedLaunching: true, localizedName: "Example",
            bundleIdentifier: defaults(row.id), launchDate: {timeIntervalSince1970: 99},
            bundleURL: {path, URLByResolvingSymlinksInPath: {path}},
            ...row,
            get hide() {
                calls.push(["hide", row.id]);
                if (options.expire) apps[0].isTerminated = true;
                return !row.refused;
            },
            get unhide() { calls.push(["unhide", row.id]); return !row.refused; },
            get forceTerminate() { calls.push(["force", row.id]); return !row.refused; },
            get terminate() { calls.push(["quit", row.id]); return !row.refused; }
        };
    });
    const workspace = {
        get frontmostApplication() { throw Error("never inspect later focus"); },
        runningApplications: {count: apps.length, objectAtIndex: i => apps[i]},
        openURL(url) {
            assert.equal(url, apps[0].bundleURL.URLByResolvingSymlinksInPath);
            calls.push(["open"]);
            return !options.failed;
        }
    };
    const $ = {
        NSWorkspace: {sharedWorkspace: workspace},
        NSProcessInfo: {processInfo: {processIdentifier: 98}},
        NSBundle: {bundleWithURL: () => ({
            bundleIdentifier: options.replaced && wait ? "example.different" : defaults(42)
        })},
        NSRunLoop: {currentRunLoop: {runUntilDate() {
            if (++wait === 3 && !options.timeout) apps[0].isTerminated = true;
        }}},
        NSDate: {dateWithTimeIntervalSinceNow: n => n}
    };
    const body = options.application
        ? application + '\ntry { run(argv); "ok" } catch (error) { error.message }'
        : script + "\nrun(argv)";
    const value = vm.runInNewContext(body, {
        argv, $, ObjC: {import() {}, unwrap: v => v}
    });
    return [value, calls];
}
const selected = {id:42};
const fixtures = [
    selected, {id:43}, {id:43}, {id:44, bundleIdentifier:"example.app42"},
    {id:45, bundleIdentifier:"com.apple.finder"}, {id:46,isHidden:true},
    {id:47,path:"/Library/Helpers/Fixture.app"}, {id:98}, {id:99},
    {id:48,refused:true}, {id:49,activationPolicy:1}
];
assert.deepEqual(run(hide,fixtures), ["1 1",[["hide",43],["hide",48]]]);
assert.deepEqual(run(hide,fixtures,{expire:true}), ["1 1",[["hide",43]]]);
assert.deepEqual(run(unhide,fixtures), ["1 0",[["unhide",46]]]);
for (const op of [hide,restart]) {
    for (const rows of [[],[selected,selected],[{id:7}],[{id:42,isTerminated:true}],
        [{id:42,isHidden:true}],[{id:42,activationPolicy:1}],
        [{id:42,launchDate:{timeIntervalSince1970:101}}],
        [{id:42,bundleIdentifier:"io.github.mkusaka.silex"}]]) {
        assert.deepEqual(run(op,rows), ["unavailable",[]]);
    }
}
assert.deepEqual(run(restart,[{id:42,localizedName:"Finder"}]), ["unavailable",[]]);
assert.deepEqual(run(restart,[{id:42,refused:true}]), ["declined",[["quit",42]]]);
assert.deepEqual(run(restart,fixtures,{timeout:true}), ["declined",[["quit",42]]]);
assert.deepEqual(run(restart,fixtures,{replaced:true}), ["failed",[["quit",42]]]);
assert.deepEqual(run(restart,fixtures,{failed:true}), ["failed",[["quit",42],["open"]]]);
assert.deepEqual(run(restart,fixtures), ["started",[["quit",42],["open"]]]);
console.log("AppKit hide, unhide and restart policy mocks passed");

const act = (action, rows = [selected], options = {}) =>
    run(["/Applications/Example.app", action], rows, {application:true, ...options});
assert.deepEqual(act("Hide"), ["ok", [["hide",42]]]);
assert.deepEqual(act("Quit"), ["ok", [["quit",42]]]);
assert.deepEqual(act("Force Quit"), ["ok", [["force",42]]]);
assert.deepEqual(act("Restart"), ["ok", [["quit",42],["open"]]]);
assert.deepEqual(act("Restart", [{id:42,isHidden:true}]), ["ok", [["quit",42],["open"]]]);
assert.deepEqual(act("Restart", [selected], {timeout:true}), ["Restart cancelled", [["quit",42]]]);
assert.deepEqual(act("Restart", [selected], {replaced:true}), ["Restart cancelled", [["quit",42]]]);
assert.deepEqual(act("Restart", [{id:42,refused:true}]), ["Restart cancelled", [["quit",42]]]);
assert.deepEqual(act("Unknown"), ["Unknown option", []]);
assert.deepEqual(act("Quit", [selected, {id:43}]), ["Ambiguous application", []]);
assert.deepEqual(act("Hide", [{id:42,path:"/Applications/Other.app"}]), ["Application unavailable", []]);
for (const change of [
    {bundleIdentifier:"com.apple.finder"}, {bundleIdentifier:"io.github.mkusaka.silex"},
    {isTerminated:true}, {isFinishedLaunching:false}
]) {
    assert.deepEqual(act("Force Quit", [{...selected,...change}]), ["Protected application", []]);
}
console.log("Selected application lifecycle mocks passed");
