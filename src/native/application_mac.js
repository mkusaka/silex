// The selected catalog path is an argument, never a fragment of program text.
function run(argv) {
    if (argv.length !== 2 || !["Hide", "Restart", "Quit", "Force Quit"].includes(argv[1])) {
        throw Error("Unknown option");
    }
    const [path, action] = argv;
    const workspace = $.NSWorkspace.sharedWorkspace;
    const list = workspace.runningApplications;
    const count = Number(list.count);
    if (!Number.isInteger(count) || count < 0 || count > 65536) throw Error("Invalid inventory");
    let selected = null;
    for (let i = 0; i < count; i++) {
        const app = list.objectAtIndex(i);
        if (app.activationPolicy !== 0 || !app.bundleURL || ObjC.unwrap(app.bundleURL.path) !== path) continue;
        if (selected) throw Error("Ambiguous application");
        selected = app;
    }
    if (!selected) throw Error("Application unavailable");
    const hidden = selected.isHidden === true || selected.isHidden === 1;
    const bundle = clean(selected.bundleIdentifier);
    const valid = () => eligible(selected, hidden) && clean(selected.bundleIdentifier) === bundle
        && ObjC.unwrap(selected.bundleURL.path) === path;
    if (!valid()) throw Error("Protected application");
    if (action === "Restart") {
        const result = restartApplication(selected, bundle, workspace, valid);
        if (result !== "started") throw Error("Restart cancelled");
        return;
    }
    const accepted = action === "Hide" ? selected.hide
        : action === "Force Quit" ? selected.forceTerminate : selected.terminate;
    if (!(accepted === true || accepted === 1)) throw Error("Request refused");
}
