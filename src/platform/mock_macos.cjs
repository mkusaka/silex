const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const app = {bundleIdentifier:'demo.editor',bundleURL:{path:'/fixtures/Other.app'}};
const reads=[];
const input=[['/fixtures/Editor.app','Editor'],['/fixtures/fix-copy.app','fix-copy'],['/fixtures/Missing.app','Missing']];
const info={CFBundleDisplayName:'Editor',CFBundleName:'Designer',CFBundleAlternateNames:['線画',false],
    MDItemKeywords:'render,shapes',CFBundleIdentifier:app.bundleIdentifier,CFBundleIconFile:'main'};
const host = {
    ObjC:{unwrap:x=>x,deepUnwrap:x=>x},
    $:{
        NSWorkspace:{sharedWorkspace:{runningApplications:{count:1,objectAtIndex:()=>app}}},
        NSDictionary:{dictionaryWithContentsOfFile:path=>{
            if (path.includes('Missing')) return null;
            return {objectForKey:key=>info[key]};
        }},
        NSFileManager:{defaultManager:{fileExistsAtPath:p=>{reads.push(p);return p.endsWith('main.icns');}}}
    }
};
vm.runInNewContext(fs.readFileSync(require.resolve('./macos.js'),'utf8'),host);
const rows=JSON.parse(JSON.stringify(host.catalog(input)));
assert.deepEqual(rows[0],{names:['Designer','線画'],keywords:['render shapes'],running:true,icon:true});
assert.equal(rows[1].running,false);
assert.equal(rows[2],null);
assert.ok(!JSON.stringify(rows).includes('/fixtures'));
reads.length=0;
info.CFBundleIconFile='../escape';
assert.equal(host.catalog(input)[0].icon,false);
assert.deepEqual(reads,[]);
console.log('Verified synthetic application names, keywords, icon and running metadata.');
