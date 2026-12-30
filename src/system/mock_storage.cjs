// Exercise Foundation request checks using synthetic identities only.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const script = fs.readFileSync(require.resolve("./storage_trash.js"), "utf8");
const request = {home:"/Home", path:"/Home/Library/Caches/Example", folder:true, device:"42", inode:"9007199254740993"};
function trial(change = {}) {
    const attrs = {
        owner: "owner",
        type: "directory",
        device: {stringValue:request.device},
        inode: {stringValue:request.inode},
        ...change,
    };
    let moves = 0;
    let checks = 0;
    const ref = {get filePathURL() {
        checks++;
        return {path:checks === 2 && change.renamed ? "/Home/Other" : request.path};
    }};
    const manager = {
        attributesOfItemAtPathError(path) {
            assert.equal(path, request.path);
            return {objectForKey:key=>attrs[key]};
        },
        trashItemAtURLResultingItemURLError(url) {
            assert.equal(url, ref);
            moves++;
            return !change.failed;
        },
    };
    const sandbox = {
        ObjC: {import(){}, unwrap:value=>value},
        request,
        $: {
            NSFileManager: {defaultManager: manager},
            NSURL: {fileURLWithPath:()=>({fileReferenceURL:ref})},
            NSFileOwnerAccountName:"owner", NSFileSystemNumber:"device", NSFileSystemFileNumber:"inode",
            NSFileType:"type", NSFileTypeDirectory:"directory", NSFileTypeRegular:"regular",
            NSHomeDirectory:()=>change.home || request.home, NSUserName:()=>"owner",
        },
    };
    const attempt = () => vm.runInNewContext(script + "\nmoveReviewed(request);", sandbox);
    if (Object.keys(change).length) assert.throws(attempt, /changed|Trash failed/);
    else attempt();
    return moves;
}
assert.equal(trial(),1);
assert.equal(trial({failed:true}),1);
for (const change of [
    {home:"/Other"}, {owner:"other"}, {renamed:true}, {type:"regular"}, {type:"symlink"},
    {device:{stringValue:"43"}}, {inode:{stringValue:"9007199254740992"}},
]) assert.equal(trial(change),0);
console.log("Storage Trash mock passed");
