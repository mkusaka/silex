// Resolve a stable window number without requesting a document title.
function run(args) {
    ObjC.import('AppKit');
    ObjC.import('CoreGraphics');
    const p = Application('System Events').applicationProcesses.whose({frontmost:true})[0];
    const pid = p.unixId();
    if (!Number.isInteger(pid) || pid <= 0 || Number(args[0]) === pid) throw Error('Invalid owner');
    const windows = p.windows();
    const w = windows[0];
    const ordinary = v => v.subrole() === 'AXStandardWindow' && !v.attributes.byName('AXMinimized').value();
    if (!ordinary(w)) throw Error('No active standard window');
    const frame = v => v.position().concat(v.size()).map(Math.round);
    const before = frame(w);
    const same = r => r.length === 4 && r.every((value, i) => Math.abs(value - before[i]) <= 1);
    const valid = id => Number.isInteger(id) && id > 0;
    let key;
    try { key = w.attributes.byName('AXWindowNumber').value(); } catch (_) {}
    if (!valid(key)) {
        const candidates = ObjC.deepUnwrap($.CGWindowListCopyWindowInfo(17, 0)).filter(row => {
            if (row.kCGWindowOwnerPID !== pid || row.kCGWindowLayer !== 0) return false;
            const b = row.kCGWindowBounds;
            return same([b.X, b.Y, b.Width, b.Height]);
        });
        if (candidates.length !== 1 || windows.filter(v => ordinary(v) && same(frame(v))).length !== 1)
            throw Error('Ambiguous window');
        key = candidates[0].kCGWindowNumber;
        if (!valid(key)) throw Error('Missing window number');
    }
    if (args.length > 1) {
        if (args.length !== 11 || Number(args[1]) !== pid || Number(args[2]) !== key ||
            !same(args.slice(7).map(Number)) || !p.frontmost() || !same(frame(w))) throw Error('Window changed');
        const attribute = w.attributes.byName('AXFullScreen');
        if (args[3] === 'fullscreen') {
            if (!attribute.settable()) throw Error('Fullscreen unavailable');
            attribute.value = !attribute.value();
        } else {
            if (attribute.value() || !w.attributes.byName('AXSize').settable() ||
                !w.attributes.byName('AXPosition').settable()) throw Error('Placement unavailable');
            w.size = [Number(args[5]), Number(args[6])];
            w.position = [Number(args[3]), Number(args[4])];
        }
        return 'ok';
    }
    const screens = $.NSScreen.screens, height = screens.objectAtIndex(0).frame.size.height;
    const data = [pid,key].concat(before);
    const outputs = [];
    for (let i=0; i<screens.count; i++) {
        const screen = screens.objectAtIndex(i);
        const convert = f => [f.origin.x,height-f.origin.y-f.size.height,f.size.width,f.size.height];
        outputs.push({full:convert(screen.frame), visible:convert(screen.visibleFrame)});
    }
    outputs.sort((a,b) => a.full[0]-b.full[0] || a.full[1]-b.full[1]);
    outputs.forEach(output => data.push(...output.visible));
    return data.map(Math.round).join(' ');
}
