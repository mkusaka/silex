// AppKit policy functions are shared with quit_mac.js. No call uses the
// current foreground application as a fallback for a missing summon target.
function run(argv) {
    const invalid = "unavailable";
    if (argv.length !== 4) return invalid;
    const [action, rawTarget, rawSelf, rawTime] = argv;
    const restart = action === "restart-frontmost";
    const hide = action === "hide-others";
    const unhide = action === "unhide-all";
    const target = pid(rawTarget), self = pid(rawSelf);
    const before = Number(rawTime);
    const host = pid($.NSProcessInfo.processInfo.processIdentifier);
    if (!self || !host || (!restart && !hide && !unhide)) return invalid;
    if (unhide ? rawTarget !== "0" || rawTime !== "0"
        : !target || target === self || target === host ||
          !Number.isSafeInteger(before) || before <= 0) return invalid;

    const workspace = $.NSWorkspace.sharedWorkspace;
    const list = workspace.runningApplications;
    const count = Number(list.count);
    if (!Number.isInteger(count) || count < 0 || count > 65536) return invalid;
    let front = null;
    const seen = new Set(), others = [];
    for (let i = 0; i < count; i++) {
        const app = list.objectAtIndex(i);
        const id = pid(app.processIdentifier);
        if (!id || id === host || id === self) continue;
        if (id === target) {
            if (front) return invalid;
            front = app;
        } else if (!restart && !seen.has(id)) others.push(app);
        seen.add(id);
    }
    const bundle = front && clean(front.bundleIdentifier);
    const valid = () => {
        if (!front || !bundle || pid(front.processIdentifier) !== target ||
            front.activationPolicy !== 0 || !(front.isHidden === false || front.isHidden === 0) ||
            !running(front) || clean(front.bundleIdentifier) !== bundle ||
            launcherBundles.some(id => bundle === id || bundle.startsWith(id + "."))) return false;
        const launched = front.launchDate.timeIntervalSince1970;
        return typeof launched === "number" && launched > 0 && launched * 1000 <= before;
    };
    if (!unhide && !valid()) return invalid;
    if (restart) {
        if (!eligible(front)) return invalid;
        return restartApplication(front, bundle, workspace, valid);
    }

    let changed = 0, failed = 0;
    for (const app of others) {
        if (hide && !valid()) { failed++; break; }
        try {
            if ((hide && clean(app.bundleIdentifier) === bundle) || !eligible(app, unhide)) continue;
            const accepted = unhide ? app.unhide : app.hide;
            if (accepted === true || accepted === 1) changed++;
            else failed++;
        } catch (_) { failed++; }
    }
    return changed + " " + failed;
}
