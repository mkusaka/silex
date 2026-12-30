// Synthetic JXA environment. Never load a framework or touch a host radio.
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { runInNewContext } = require("node:vm");
const assert = require("node:assert/strict");
const script = readFileSync(join(__dirname, "bluetooth.js"), "utf8");
const address = "11:22:33:44:aa:bb";
const calls = [];
const imports = [];
const device = {
    addressString: "11-22-33-44-AA-BB", nameOrAddress: "Speaker",
    isPaired: true, isConnected: false,
    get openConnection() { calls.push("connect"); return 0; },
    get closeConnection() { calls.push("disconnect"); return 0; }
};
function request(action, auth = 3, devices = [device], id = address) {
    imports.length = 0;
    const input = JSON.stringify({action, address: id});
    const pairedDevices = {count: devices.length, objectAtIndex: i => devices[i]};
    const $ = {
        NSFileHandle: {fileHandleWithStandardInput: {readDataToEndOfFile: input}},
        NSString: {alloc: {initWithDataEncoding: s => s}},
        CBManager: {authorization: auth},
        IOBluetoothDevice: {pairedDevices}
    };
    const ObjC = {unwrap: s => s, import: name => imports.push(name)};
    return JSON.parse(runInNewContext(script + "\nrun()", {$, ObjC}));
}
for (const auth of [0, 1, 2, null, 4]) {
    assert.deepEqual(request("background", auth), []);
    assert.deepEqual(imports, ["Foundation", "CoreBluetooth"]);
    if (auth !== 0) assert.throws(() => request("list", auth));
    assert.throws(() => request("connect", auth));
}
const rows = [{address, name: "Speaker", connected: false}];
assert.deepEqual(request("list", 0), rows);
assert.deepEqual(request("background"), rows);
assert.deepEqual(request("list", 3, []), []);
assert.throws(() => request("list", 3, Array(513)));
assert.throws(() => request("pair"));
assert.throws(() => request("connect", 3, [device, device]));
assert.throws(() => request("connect", 3, [device], "11:22:33:44:AA:BC"));
assert.throws(() => request("connect", 3, [device], "11-22:33:44:AA:BB"));
assert.throws(() => request("disconnect"));
device.isConnected = null;
assert.throws(() => request("connect"));
device.isConnected = false;
device.isPaired = false;
assert.deepEqual(request("list"), []);
assert.throws(() => request("connect"));
device.isPaired = true;
assert.deepEqual(calls, []);
assert.equal(request("connect"), "ok");
device.isConnected = true;
assert.throws(() => request("connect"));
assert.equal(request("disconnect"), "ok");
const failed = Object.create(device, {
    closeConnection: {get() {calls.push("error"); return -1;}}
});
assert.throws(() => request("disconnect", 3, [failed]));
assert.deepEqual(calls, ["connect", "disconnect", "error"]);
console.log("Bluetooth mock authorization, inventory and connection checks passed");
