// Read plist dictionaries as data. Do not load code from application bundles.
function catalog(rows) {
    const paths = new Set(), ids = new Set();
    const live = $.NSWorkspace.sharedWorkspace.runningApplications;
    for (let i=0; i<live.count; i++) {
        const app = live.objectAtIndex(i);
        try {
            const id = ObjC.unwrap(app.bundleIdentifier);
            if (id) ids.add(id);
            const path = ObjC.unwrap(app.bundleURL.path);
            if (path) paths.add(path);
        } catch (_) {}
    }
    const manager = $.NSFileManager.defaultManager;
    return rows.map(([path,stem]) => {
        try {
            const plist = $.NSDictionary.dictionaryWithContentsOfFile(path+'/Contents/Info.plist');
            const value = key => ObjC.deepUnwrap(plist.objectForKey(key));
            const words = key => [].concat(value(key)).filter(v=>typeof v==='string' && v.trim()).slice(0,32);
            const names = words('CFBundleDisplayName').concat(words('CFBundleName'),words('CFBundleAlternateNames'))
                .filter(n=>n.toLowerCase()!==stem.toLowerCase()).slice(0,32).map(n=>n.slice(0,100));
            const keywords = words('MDItemKeywords').map(s=>s.replace(/,/g,' ').slice(0,160));
            const id = value('CFBundleIdentifier');
            const running = paths.has(path) || (ids.has(id) && !stem.includes('fix-'));
            const image = words('CFBundleIconFile')[0] || words('CFBundleIconName')[0];
            const icon = !!image && !/[\/\\\x00-\x1f]/.test(image) && !['.','..'].includes(image) &&
                [image,image+'.icns','Assets.car'].some(name=>manager.fileExistsAtPath(path+'/Contents/Resources/'+name));
            return {names, keywords, running, icon};
        } catch (_) { return null; }
    });
}
function run() {
    ObjC.import('AppKit');
    const input = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    return JSON.stringify(catalog(JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(input,$.NSUTF8StringEncoding)))));
}
