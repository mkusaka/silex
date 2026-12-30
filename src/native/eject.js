// A fixed, confirmed request. Ignore volumes without a positive local,
// external identity. Never force an unmount or fall back to Finder.
function eject(provider) {
    function eligible(volume) {
        return volume && volume.local === true && volume.internal === false &&
            (volume.ejectable === true || volume.removable === true) &&
            typeof volume.path === 'string' && /^\/Volumes\/[^/]+$/.test(volume.path) &&
            !['/Volumes/.','/Volumes/..'].includes(volume.path) &&
            typeof volume.id === 'string' && volume.id.length>0;
    }
    const volumes=provider.scan().filter(eligible);
    if (volumes.length>256) throw Error('Too many mounted volumes');
    const seen = new Set();
    let succeeded=0, skipped=0, failed=0;
    for (const volume of volumes) {
        if (seen.has(volume.path)) continue;
        seen.add(volume.path);
        try {
            // Earlier requests can unmount several partitions. Resolve
            // the URL again before touching the next mount point.
            const current=provider.recheck(volume);
            if (!eligible(current) || current.id!==volume.id || current.path!==volume.path) {
                skipped++;
                continue;
            }
            if (provider.eject(current)) succeeded++;
            else failed++;
        } catch (_) { failed++; }
    }
    return [succeeded,skipped,failed].join(' ');
}

function run() {
    ObjC.import('AppKit');
    const manager=$.NSFileManager.defaultManager;
    const workspace=$.NSWorkspace.sharedWorkspace;
    const keys=$([$.NSURLVolumeIsInternalKey,$.NSURLVolumeIsLocalKey,$.NSURLVolumeIsRemovableKey,
        $.NSURLVolumeIsEjectableKey,$.NSURLVolumeUUIDStringKey]);
    function inspect(url) {
        if (!url || !url.isFileURL) return null;
        try {
            const values=url.resourceValuesForKeysError(keys,Ref());
            const flag=key=>{
                const value=ObjC.unwrap(values.objectForKey(key));
                if (value===true || value===1) return true;
                if (value===false || value===0) return false;
                return null;
            };
            return {
                url, path:ObjC.unwrap(url.path),
                id:ObjC.unwrap(values.objectForKey($.NSURLVolumeUUIDStringKey)),
                internal:flag($.NSURLVolumeIsInternalKey),local:flag($.NSURLVolumeIsLocalKey),
                removable:flag($.NSURLVolumeIsRemovableKey),ejectable:flag($.NSURLVolumeIsEjectableKey)
            };
        } catch (_) {return null;}
    }
    return eject({
        scan(){
            const urls=manager.mountedVolumeURLsIncludingResourceValuesForKeysOptions(keys,$.NSVolumeEnumerationSkipHiddenVolumes);
            if (!urls || !Number.isInteger(urls.count)) throw Error('Volume enumeration failed');
            const rows=[];
            for(let i=0;i<urls.count;i++) rows.push(inspect(urls.objectAtIndex(i)));
            return rows;
        },
        recheck(volume){return inspect($.NSURL.fileURLWithPath(volume.path));},
        eject(volume){return workspace.unmountAndEjectDeviceAtURLError(volume.url,Ref());}
    });
}
