const assert=require('node:assert/strict');
const vm=require('node:vm');
const fs=require('node:fs');
const request={pid:123,bundle:'example.editor',launcher:45};
let secured=false, trusted=true;
const fields={AXIdentifier:'open-panel',AXWindowNumber:37,AXMinimized:false};
const button={AXIdentifier:'open'};
const attributes=values=>({byName:key=>({value:()=>values[key]})});
fields.AXDefaultButton={attributes:attributes(button)};
const node={
    attributes:attributes(fields),role:()=> 'AXWindow',subrole:()=> 'AXDialog',
    position:()=>[0,25],size:()=>[800,600],sheets:()=>[],
    name(){throw Error('No title reads');}
};
const sheet={...node,role:()=> 'AXSheet'};
const host={
    ObjC:{unwrap:x=>x,deepUnwrap:x=>x},
    $:{
        AXIsProcessTrusted:()=>trusted, IsSecureEventInputEnabled:()=>secured,
        NSWorkspace:{sharedWorkspace:{frontmostApplication:{processIdentifier:45}}},
        NSRunningApplication:{runningApplicationWithProcessIdentifier:()=>({bundleIdentifier:request.bundle})}
    },
    Application:()=>({applicationProcesses:{whose:()=>()=>[{windows:[node]}]}})
};
vm.runInNewContext(fs.readFileSync(require.resolve('./probe.js'),'utf8'),host);
assert.equal(host.probe(request).attached,false);
node.sheets=()=>[sheet];
assert.equal(host.probe(request).attached,true);
node.sheets=()=>[sheet,sheet];
assert.equal(host.probe(request),null);
node.sheets=()=>[sheet];
sheet.sheets=()=>[{}];
assert.equal(host.probe(request),null);
sheet.sheets=()=>[];
fields.AXIdentifier='save-panel';
assert.equal(host.probe(request),null);
fields.AXIdentifier='NSOpenPanel';
button.AXIdentifier='SaveFile';
assert.equal(host.probe(request),null);
button.AXIdentifier='Open';
assert.equal(host.probe(request).window,37);
secured=true;
assert.equal(host.probe(request),null);
secured=false;
trusted=false;
assert.equal(host.probe(request),null);
trusted=true;
assert.equal(host.probe({...request,bundle:'example.other'}),null);
assert.equal(host.probe({...request,launcher:999}),null);
console.log('Verified synthetic open panels, attached sheets and secure-input exclusion.');
