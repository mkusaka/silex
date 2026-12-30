// NSRunningApplication.terminate requests a normal quit. Applications may
// present a save dialog or decline. Return counts only, never app identities.
ObjC.import("AppKit");

const systemBundles = [
    "finder", "dock", "windowserver", "systemuiserver", "controlcenter",
    "notificationcenterui", "usernotificationcenter", "loginwindow", "spotlight",
    "wallpaper.agent", "coreservices.uiagent", "securityagent"
].map(name => "com.apple." + name);
const protectedNames = [
    "finder", "dock", "windowserver", "systemuiserver", "controlcenter", "control center",
    "notificationcenter", "notification center", "loginwindow", "usernotificationcenter",
    "coreservicesuiagent", "securityagent", "spotlight",
    "switchblade", "switchblade dev", "switchblade-dev", "silex", "silex dev", "silex-dev"
];
const launcherBundles = [
    "anomaly.switchblade", "com.anomaly.switchblade", "com.kitlangton.switchblade",
    "io.github.mkusaka.silex", "com.mkusaka.silex"
];

function pid(value) {
    return /^[1-9][0-9]{0,9}$/.test(String(value)) && Number(value) <= 2147483647 ? Number(value) : 0;
}
function clean(value) {
    const text = ObjC.unwrap(value);
    return typeof text === "string" ? text.trim().toLowerCase() : "";
}
function excludedPath(value) {
    const path = clean(value).replace(/\/+$/, "");
    if (!path.startsWith("/") || !path.endsWith(".app")) return true;
    const stem = path.slice(path.lastIndexOf("/") + 1, -4).trim();
    if (protectedNames.indexOf(stem) >= 0) return true;
    return [".app/contents/", "/xpcservices/", "/helpers/", "/loginitems/",
        "/privateframeworks/", "/privilegedhelpertools/"].some(marker => path.indexOf(marker) >= 0)
        || (path.startsWith("/system/library/coreservices/")
            && !path.startsWith("/system/library/coreservices/applications/"));
}
function running(app) {
    const stopped = app.isTerminated;
    return stopped === false || stopped === 0;
}
function eligible(app, onlyHidden) {
    if (app.activationPolicy !== 0 || !running(app)) return false;
    const hidden = app.isHidden;
    const ready = app.isFinishedLaunching;
    if (!(ready === true || ready === 1)) return false;
    if (onlyHidden === true ? !(hidden === true || hidden === 1)
        : !(hidden === false || hidden === 0)) return false;
    const bundle = clean(app.bundleIdentifier);
    const name = clean(app.localizedName);
    if (!bundle || !name || systemBundles.indexOf(bundle) >= 0 || protectedNames.indexOf(name) >= 0) return false;
    if (launcherBundles.some(id => bundle === id || bundle.startsWith(id + "."))) return false;
    const url = app.bundleURL;
    return !excludedPath(url.path) && !excludedPath(url.URLByResolvingSymlinksInPath.path);
}

// Shared with the catalog selection and foreground restart handlers.
function restartApplication(front, bundle, workspace, valid) {
    const url = front.bundleURL.URLByResolvingSymlinksInPath;
    const matches = () => clean($.NSBundle.bundleWithURL(url).bundleIdentifier) === bundle;
    if (!matches() || !valid()) return "unavailable";
    const accepted = front.terminate;
    if (!(accepted === true || accepted === 1)) return "declined";
    for (let i = 0; i < 50 && running(front); i++) {
        $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(0.1));
    }
    if (!(front.isTerminated === true || front.isTerminated === 1)) return "declined";
    try { return matches() && workspace.openURL(url) ? "started" : "failed"; }
    catch (_) { return "failed"; }
}

function run(argv) {
    const invalid = "0 0 1";
    if (argv.length !== 3 || (argv[0] !== "all" && argv[0] !== "others")) return invalid;
    const others = argv[0] === "others";
    const exempt = pid(argv[1]);
    const self = pid(argv[2]);
    if (!self || (others ? !exempt || exempt === self : argv[1] !== "0")) return invalid;
    let requests = 0, skipped = 0, failures = 0;
    try {
        const host = pid($.NSProcessInfo.processInfo.processIdentifier);
        if (!host || exempt === host) return invalid;
        const list = $.NSWorkspace.sharedWorkspace.runningApplications;
        const count = Number(list.count);
        if (!Number.isInteger(count) || count < 0 || count > 65536) return invalid;
        const seen = new Set();
        const targets = [];
        let retained = null;
        // Validate the entire snapshot before making the first request.
        for (let i = 0; i < count; i++) {
            const app = list.objectAtIndex(i);
            const id = pid(app.processIdentifier);
            if (!id || id === self || id === host || seen.has(id)) {
                skipped++;
                continue;
            }
            seen.add(id);
            if (id === exempt) {
                retained = app;
                skipped++;
                continue;
            }
            targets.push(app);
        }
        const valid = () => !others || (retained && running(retained)
            && pid(retained.processIdentifier) === exempt);
        if (!valid()) return invalid;
        for (const app of targets) {
            if (!valid()) {
                failures++;
                break;
            }
            try {
                if (!eligible(app)) {
                    skipped++;
                    continue;
                }
                // Zero-argument Objective-C methods are properties in JXA.
                const accepted = app.terminate;
                if (accepted === true || accepted === 1) requests++;
                else failures++;
            } catch (_) {
                failures++;
            }
        }
    } catch (_) {
        failures++;
    }
    return [requests, skipped, failures].join(" ");
}
