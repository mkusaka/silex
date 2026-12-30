const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const host = {};
vm.runInNewContext(fs.readFileSync(require.resolve('./notifications.js'),'utf8'), host);
let performed=[];
let observed=0;
function node(names=[], children=[], subrole='', description='', role='AXGroup') {
    return {
        actions() {
            observed++;
            return names.map(name=>({name:()=>name,perform:()=>performed.push(name)}));
        },
        role:()=>role,subrole:()=>subrole,uiElements:()=>children,
        attributes:{byName:key=>{assert.equal(key,'AXDescription');return {value:()=>description};}}
    };
}
const run=(nodes, current=true)=>host.dismiss({owner:()=>123, current:id=>current && id===123, windows:()=>nodes});
const button=(subrole,desc)=>node(['AXPress'],[],subrole,desc,'AXButton');
assert.equal(run([
    node(['AXClose','AXClearAll'],[node(['AXClose'])]),
    node([], [button('AXCloseButton','閉じる'),button('','Clear All'),button('','Open')]),
    node(['AXOpen','AXPress']),node(['AXCloseDocument']),
]),3);
assert.deepEqual(performed,['AXClearAll','AXPress','AXPress']);
performed=[];
assert.equal(run([node(['Name:Close','Name:Clear All'])]),1);
assert.deepEqual(performed,['Name:Clear All']);
performed=[];
assert.throws(()=>run([node(['AXClose'])],false),/changed/);
assert.deepEqual(performed,[]);
let deep=node(['AXClose']);
for(let i=0;i<7;i++) deep=node([],[deep]);
assert.equal(run([deep]),0);
observed=0;
assert.equal(run([...Array.from({length:256},()=>node()),node(['AXClose'])]),0);
assert.equal(observed,256);
assert.equal(host.dismiss({owner:()=>null}),0);
console.log('Verified bounded Notification Center actions using synthetic controls.');
