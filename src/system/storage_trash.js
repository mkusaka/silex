// Recheck Foundation's user and file identity immediately before trashing.
// No script source or process arguments contain user paths.
ObjC.import("Foundation");
function moveReviewed(request) {
    const manager = $.NSFileManager.defaultManager;
    const source = $.NSURL.fileURLWithPath(request.path);
    const ref = source.fileReferenceURL;
    if (ObjC.unwrap($.NSHomeDirectory()) !== request.home ||
        ObjC.unwrap(ref.filePathURL.path) !== request.path) throw Error("Path changed");
    const attrs = manager.attributesOfItemAtPathError(request.path, null);
    const field = key => attrs.objectForKey(key);
    const kind = request.folder ? $.NSFileTypeDirectory : $.NSFileTypeRegular;
    if (ObjC.unwrap(field($.NSFileOwnerAccountName)) !== ObjC.unwrap($.NSUserName()) ||
        ObjC.unwrap(field($.NSFileType)) !== ObjC.unwrap(kind) ||
        ObjC.unwrap(field($.NSFileSystemNumber).stringValue) !== request.device ||
        ObjC.unwrap(field($.NSFileSystemFileNumber).stringValue) !== request.inode ||
        ObjC.unwrap(ref.filePathURL.path) !== request.path) throw Error("Item changed");
    if (!manager.trashItemAtURLResultingItemURLError(ref, null, null)) throw Error("Trash failed");
}
function run() {
    const data = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    moveReviewed(JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding))));
}
