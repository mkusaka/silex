// A window is movable only if the public on-screen list and Accessibility
// agree on its owner and unique frame. Never return a document title.
function observe(q) {
    const screens = $.NSScreen.screens;
    const rows = ['WINFRAME_V1', 'PRIMARY\t' + screens.objectAtIndex(0).frame.size.height];
    for (let i = 0; i < screens.count; i++) {
        const display = screens.objectAtIndex(i);
        const fields = r => [r.origin.x, r.origin.y, r.size.width, r.size.height];
        rows.push(['SCR', i].concat(fields(display.frame), fields(display.visibleFrame),
            display.backingScaleFactor).join('\t'));
    }
    const clean = s => String(s || '').replace(/[\x00-\x1f\x7f]/g, ' ').trim();
    const apps = $.NSWorkspace.sharedWorkspace.runningApplications;
    const owners = {};
    for (let i = 0; i < apps.count; i++) {
        const app = apps.objectAtIndex(i);
        const pid = Number(app.processIdentifier);
        if (!pid || pid === q.launcher || Number(app.activationPolicy) !== 0 || app.hidden) continue;
        const bundle = clean(ObjC.unwrap(app.bundleIdentifier));
        if (bundle) owners[pid] = {bundle, app: clean(ObjC.unwrap(app.localizedName))};
    }
    const listed = ObjC.deepUnwrap($.CGWindowListCopyWindowInfo(17, 0))
        .filter(r => r.kCGWindowLayer === 0 && owners[r.kCGWindowOwnerPID]);
    const se = Application('System Events');
    const frame = w => w.position().concat(w.size()).map(Math.round);
    const same = (a, b) => a.length === 4 && a.every((n, i) => Math.abs(n - b[i]) <= 1);
    const bounds = r => {
        const b = r.kCGWindowBounds;
        return [b.X, b.Y, b.Width, b.Height].map(Math.round);
    };
    const matched = [];
    for (const row of listed) {
        const pid = row.kCGWindowOwnerPID;
        const owner = owners[pid];
        const wid = row.kCGWindowNumber;
        const rect = bounds(row);
        if (rect[2] < 1 || rect[3] < 1) continue;
        try {
            if (!owner.windows) {
                const p = se.applicationProcesses.whose({unixId: pid})[0];
                owner.windows = p.windows().filter(w => w.subrole() === 'AXStandardWindow' &&
                    !w.attributes.byName('AXMinimized').value() &&
                    !w.attributes.byName('AXFullScreen').value());
            }
            const candidates = owner.windows.filter(w => same(frame(w), rect));
            if (candidates.length !== 1 ||
                listed.filter(r => r.kCGWindowOwnerPID === pid && same(bounds(r), rect)).length !== 1) {
                rows.push('WAMBIG\t' + owner.bundle);
                continue;
            }
            const w = candidates[0];
            let flags = 48;
            if (w.attributes.byName('AXPosition').settable()) flags |= 4;
            if (w.attributes.byName('AXSize').settable()) flags |= 8;
            rows.push(['WFRAME', wid, pid, owner.bundle, owner.app].concat(rect, flags).join('\t'));
            if (q.move && flags === 60 && q.move.pid === pid && q.move.wid === wid &&
                q.move.bundle === owner.bundle && same(rect, q.move.before)) matched.push(w);
        } catch (_) {
            rows.push('WAMBIG\t' + owner.bundle);
        }
    }
    if (!q.move) return rows.join('\n');
    if (matched.length !== 1 || rows.indexOf('WAMBIG\t' + q.move.bundle) >= 0 ||
        !same(frame(matched[0]), q.move.before)) throw Error('Window changed');
    const w = matched[0];
    w.size = q.move.after.slice(2);
    w.position = q.move.after.slice(0, 2);
    delay(0.12);
    return observe({launcher: q.launcher});
}

function run() {
    ObjC.import('AppKit');
    ObjC.import('CoreGraphics');
    const input = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    return observe(JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(input, $.NSUTF8StringEncoding))));
}
