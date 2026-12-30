const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const file = '/fixtures/report ①.txt';
const viewer = '/fixtures/Viewer.app';
const editor = '/fixtures/Editor.app';
const urls = [editor, viewer, editor, '/fixtures/Rejected.txt'];
const launched = [];
const ws = {
    URLForApplicationToOpenURL: () => ({isFileURL:true,path:viewer}),
    URLsForApplicationsToOpenURL: input => {
        assert.equal(input,file);
        return {count:urls.length,objectAtIndex:i=>({isFileURL:true,path:urls[i]})};
    },
    openFileWithApplication(target,path) {launched.push([target,path]);return true;}
};
const host = {
    ObjC:{unwrap:s=>s},
    $:{
        NSWorkspace:{sharedWorkspace:ws},
        NSFileManager:{defaultManager:{
            fileExistsAtPath:path=>path===file || urls.includes(path),
            displayNameAtPath:path=>path.split('/').pop()
        }},
        NSURL:{fileURLWithPath:s=>s}
    }
};
vm.runInNewContext(fs.readFileSync(require.resolve('./mac.js'),'utf8'),host);
assert.equal(host.choose({file,handler:null}), '1\tViewer.app\t'+viewer+'\n0\tEditor.app\t'+editor);
assert.throws(()=>host.choose({file,handler:'/fixtures/Rejected.txt'}),/Handler changed/);
assert.throws(()=>host.choose({file:'missing',handler:editor}),/File missing/);
assert.deepEqual(launched,[]);
assert.equal(host.choose({file,handler:editor}),'ok');
assert.deepEqual(launched,[[file,editor]]);
urls.length=0;
assert.throws(()=>host.choose({file,handler:editor}),/Handler changed/);
console.log('Verified one-shot application selection against mock NSWorkspace.');
