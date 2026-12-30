// Query and invoke in separate calls. Never accept an unlisted application.
function choose(request) {
    const ws = $.NSWorkspace.sharedWorkspace;
    const fm = $.NSFileManager.defaultManager;
    if (!fm.fileExistsAtPath(request.file)) throw Error('File missing');
    const file = $.NSURL.fileURLWithPath(request.file);
    const seen = new Set();
    const items = [];
    function add(url, primary) {
        if (!url || !url.isFileURL) return;
        const path = ObjC.unwrap(url.path);
        if (!path || !path.startsWith('/') || !/\.app$/i.test(path) ||
            /[\x00-\x1f\x7f]/.test(path) || seen.has(path) || !fm.fileExistsAtPath(path)) return;
        const name = ObjC.unwrap(fm.displayNameAtPath(path)).replace(/[\x00-\x1f\x7f]/g,' ').trim();
        if (!name) return;
        seen.add(path);
        items.push({primary, name, path});
    }
    add(ws.URLForApplicationToOpenURL(file), true);
    const urls = ws.URLsForApplicationsToOpenURL(file);
    for (let i=0; i<urls.count && items.length<256; i++) add(urls.objectAtIndex(i), false);
    if (request.handler !== null) {
        if (!seen.has(request.handler)) throw Error('Handler changed');
        if (!ws.openFileWithApplication(request.file, request.handler)) throw Error('Open failed');
        return 'ok';
    }
    items.sort((a,b) => Number(b.primary)-Number(a.primary) || a.name.localeCompare(b.name));
    return items.map(a => [Number(a.primary), a.name, a.path].join('\t')).join('\n');
}
function run() {
    ObjC.import('AppKit');
    const input = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    return choose(JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(input,$.NSUTF8StringEncoding))));
}
