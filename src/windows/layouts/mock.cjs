// Run the production adapter against synthetic public CG and AX records.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync(require.resolve('./mac.js'), 'utf8');
const group = rows => ({count: rows.length, objectAtIndex: i => rows[i]});
const screen = {origin:{x:0,y:0},size:{width:1280,height:960}};
const app = {localizedName:'Editor', bundleIdentifier:'example.editor', processIdentifier:123,activationPolicy:0};
const rect = [40,60,800,600];
const writes = [];
let resizable = true;
let duplicate = false;
const win = {
    name() {throw Error('Document titles must not be requested');},
    subrole: () => 'AXStandardWindow',
    attributes: {byName: name => ({
        value: () => false,
        settable: () => name === 'AXPosition' || resizable
    })},
    get position() {return () => rect.slice(0, 2);},
    set position(p) {writes.push('position');rect.splice(0,2,...p);},
    get size() {return () => rect.slice(2);},
    set size(p) {writes.push('size');rect.splice(2,2,...p);}
};
const host = {
    ObjC:{unwrap:v=>v,deepUnwrap:v=>v},
    $:{
        NSScreen:{screens:group([{frame:screen,visibleFrame:screen,backingScaleFactor:2}])},
        NSWorkspace:{sharedWorkspace:{runningApplications:group([app])}},
        CGWindowListCopyWindowInfo(flags,mode) {
            assert.equal(flags,17);
            assert.equal(mode,0);
            const row={kCGWindowLayer:0,kCGWindowOwnerPID:123,kCGWindowNumber:55,
                kCGWindowBounds:{X:rect[0],Y:rect[1],Width:rect[2],Height:rect[3]}};
            return duplicate?[row,{...row,kCGWindowNumber:56}]:[row];
        }
    },
    Application(name) {
        assert.equal(name,'System Events');
        return {applicationProcesses:{whose:q=>q.unixId===123?[{windows:()=>[win]}]:[]}};
    },
    delay: seconds => assert.equal(seconds,0.12)
};
vm.runInNewContext(source, host);
const observe = move => host.observe({launcher:900,move});
assert.match(observe(),/WFRAME\t55\t123\texample.editor\tEditor\t40\t60\t800\t600\t60/);
const request={pid:123,wid:55,bundle:app.bundleIdentifier,before:[...rect],after:[10,20,640,480]};
for(const mismatch of [{pid:99},{wid:88},{bundle:'other.app'},{before:[80,60,800,600]}]) {
    assert.throws(()=>observe({...request,...mismatch}),/Window changed/);
}
assert.doesNotMatch(host.observe({launcher:123}),/WFRAME/);
resizable=false;
assert.throws(()=>observe(request),/Window changed/);
resizable=true;
duplicate=true;
assert.match(observe(),/WAMBIG/);
assert.throws(()=>observe(request),/Window changed/);
assert.deepEqual(writes,[]);
duplicate=false;
assert.match(observe(request),/10\t20\t640\t480\t60/);
assert.deepEqual(writes,['size','position']);
assert.throws(()=>observe(request),/Window changed/);
console.log('Verified mocked window snapshot, identity guards and one reviewed placement.');
