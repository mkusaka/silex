const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const host = {};
vm.runInNewContext(fs.readFileSync(require.resolve('./eject.js'),'utf8'), host);
const drive={path:'/Volumes/Fixture',id:'one',local:true,internal:false,removable:true};
const alternate=(id,extra={})=>({...drive,id,path:'/Volumes/'+id,...extra});
const calls=[];
const provider={
    scan:()=>[
        null,drive,drive,alternate('Card',{removable:false,ejectable:true}),
        alternate('Internal',{internal:true}), alternate('Unknown',{internal:undefined}),
        alternate('Network',{local:false}), alternate('Root',{path:'/'}),
        alternate('Virtual',{removable:false}), alternate('Empty',{id:''}),
        alternate('Changed'),alternate('Gone'),alternate('Busy')
    ],
    recheck(volume) {
        if (volume.id==='Changed') return {...volume,id:'replacement'};
        if (volume.id==='Gone') return null;
        return volume;
    },
    eject(volume){calls.push(volume.id);return volume.id!=='Busy';}
};
assert.equal(host.eject(provider),'2 2 1');
assert.deepEqual(calls,['one','Card','Busy']);
assert.equal(host.eject({...provider,scan:()=>[]}),'0 0 0');
assert.throws(()=>host.eject({...provider,scan:()=>Array(257).fill(drive)}),/Too many/);
assert.deepEqual(calls,['one','Card','Busy']);
console.log('Verified synthetic external volume eligibility, stale mounts and partial ejections.');
