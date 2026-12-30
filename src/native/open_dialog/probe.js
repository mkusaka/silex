// Only role, identifiers and geometry are used. Never traverse text fields.
function probe(q) {
    if (!$.AXIsProcessTrusted() || $.IsSecureEventInputEnabled()) return null;
    const ws = $.NSWorkspace.sharedWorkspace;
    if (Number(ws.frontmostApplication.processIdentifier)!==q.launcher) return null;
    const owner = $.NSRunningApplication.runningApplicationWithProcessIdentifier(q.pid);
    if (!owner || owner.terminated || ObjC.unwrap(owner.bundleIdentifier)!==q.bundle) return null;
    const processes = Application('System Events').applicationProcesses.whose({unixId:q.pid})();
    if (processes.length!==1) return null;
    const process = processes[0];
    const window = process.windows[0];
    const attr = (node,key) => node.attributes.byName(key).value();
    const frame = node => node.position().concat(node.size()).map(Math.round);
    if (attr(window,'AXMinimized')) return null;
    const sheets = window.sheets();
    if (sheets.length>1) return null;
    const attached = sheets.length===1;
    const panel = attached ? sheets[0] : window;
    if (panel.sheets().length!==0) return null;
    const role=panel.role(), subtype=panel.subrole() || '';
    if (attached ? role!=='AXSheet' || !['','AXSheet','AXDialog'].includes(subtype)
                 : role!=='AXWindow' || !['AXDialog','AXSheet'].includes(subtype)) return null;
    const identifier=String(attr(panel,'AXIdentifier')).toLowerCase();
    if (!['open-panel','nsopenpanel'].includes(identifier)) return null;
    const button=attr(panel,'AXDefaultButton');
    if (!button || /save/i.test(String(attr(button,'AXIdentifier')))) return null;
    let number;
    try { number=attr(window,'AXWindowNumber'); } catch (_) {}
    if (!Number.isInteger(number) || number<=0) {
        const rect=frame(window);
        const matches=ObjC.deepUnwrap($.CGWindowListCopyWindowInfo(17,0)).filter(r=>{
            if (r.kCGWindowOwnerPID!==q.pid || r.kCGWindowLayer!==0) return false;
            const b=r.kCGWindowBounds;
            return [b.X,b.Y,b.Width,b.Height].every((n,i)=>Math.abs(n-rect[i])<=1);
        });
        if (matches.length!==1) return null;
        number=matches[0].kCGWindowNumber;
    }
    if ($.IsSecureEventInputEnabled() || Number(ws.frontmostApplication.processIdentifier)!==q.launcher) return null;
    return {window:number,attached,identifier,frame:frame(panel)};
}
function run() {
    ObjC.import('AppKit');
    ObjC.import('ApplicationServices');
    ObjC.import('CoreGraphics');
    ObjC.import('Carbon');
    const input=$.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    const request=JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(input,$.NSUTF8StringEncoding)));
    return JSON.stringify(probe(request));
}
