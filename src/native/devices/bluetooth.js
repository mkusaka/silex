// JXA bridge. Keep CoreBluetooth authorization separate from device enumeration.
function operate(request) {
    const action = request.action;
    const listing = action === "background" || action === "list";
    if (!listing && action !== "connect" && action !== "disconnect")
        throw Error("Unknown Bluetooth action");
    ObjC.import("CoreBluetooth");
    const auth = $.CBManager.authorization;
    if (auth !== 3) {
        if (action === "background") return [];
        if (action !== "list" || auth !== 0) throw Error("Bluetooth access required");
    }
    ObjC.import("IOBluetooth");
    const devices = $.IOBluetoothDevice.pairedDevices;
    if (!devices || !Number.isInteger(devices.count) || devices.count > 512)
        throw Error("Invalid inventory");
    function identity(address) {
        if (typeof address !== "string" ||
            !/^[0-9a-f]{2}([-:])[0-9a-f]{2}(?:\1[0-9a-f]{2}){4}$/i.test(address)) return "";
        const key = address.replace(/-/g, ":").toLowerCase();
        return key === "00:00:00:00:00:00" ? "" : key;
    }
    function flag(value) {
        if (value === true || value === 1) return true;
        if (value === false || value === 0) return false;
        throw Error("Unknown Bluetooth device state");
    }
    const selected = identity(request.address);
    const rows = [];
    let target = null;
    for (let i = 0; i < devices.count; i++) {
        const device = devices.objectAtIndex(i);
        const address = identity(ObjC.unwrap(device.addressString));
        if (!address || !flag(device.isPaired)) continue;
        if (listing) {
            const name = ObjC.unwrap(device.nameOrAddress);
            rows.push({
                address,
                name: typeof name === "string" && name.trim() && !/[\x00-\x1f\x7f]/.test(name) ?
                    name.trim().slice(0, 256) : address,
                connected: flag(device.isConnected)
            });
        } else if (address === selected) {
            if (target) throw Error("Ambiguous device");
            target = device;
        }
    }
    if (listing) return rows;
    const disconnect = action === "disconnect";
    if (!target || !flag(target.isPaired) || flag(target.isConnected) !== disconnect)
        throw Error("Refresh device selection");
    if ((disconnect ? target.closeConnection : target.openConnection) !== 0)
        throw Error("Bluetooth request failed");
    return "ok";
}
function run() {
    ObjC.import("Foundation");
    const data = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    const input = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding));
    return JSON.stringify(operate(JSON.parse(input)));
}
