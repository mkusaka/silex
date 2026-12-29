// Run the embedded macOS program against synthetic clipboard and focus objects.
// All bridge arguments are test doubles. No native automation is used.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const rust = fs.readFileSync(path.join(__dirname, "../src/clipboard_os.rs"), "utf8");
const source = rust.split('const MAC: &str = r#"')[1].split('"#;')[0];
const program = Function("$", "ObjC", "Application", source + "\nreturn run()");
let input;
let clicks = 0;
let secure = false;
const menu = {
  attributes: {
    byName(key) {
      return { value: () => key.endsWith("Char") ? "V" : 0 };
    },
  },
  enabled: () => true,
  click: () => clicks++,
};
const focus = {
  role: () => "AXTextArea",
  subrole: () => secure ? "AXSecureTextField" : "",
};
const editor = {
  attributes: { byName: () => ({ value: () => focus }) },
  menuBars: [{ menuBarItems: () => [{ menus: [{ menuItems: () => [menu] }] }] }],
};
const application = () => ({ applicationProcesses: { whose: () => [editor] } });
const bridge = { import: () => {}, unwrap: x => x, deepUnwrap: x => x };
const board = {
  changeCount: 50,
  types: ["public.file-url"],
  pasteboardItems: { count: 1 },
  writeObjects(items) {
    this.latest = items[0];
    this.changeCount++;
    return true;
  },
  stringForType() { return this.latest },
};
const kit = {
  NSString: { alloc: { initWithDataEncoding: () => JSON.stringify(input) } },
  NSFileHandle: { fileHandleWithStandardInput: {} },
  NSPasteboard: { generalPasteboard: board },
  NSURL: { fileURLWithPath: path => ({ path, isFileURL: true }), URLWithString: x => x },
  NSWorkspace: { sharedWorkspace: { frontmostApplication: { processIdentifier: 3, bundleIdentifier: "demo" } } },
};
function run(arg) {
  input = arg;
  return JSON.parse(program(kit, bridge, application));
}
assert.deepEqual(run({ gifCopy: "sample.gif" }), { ok: true, sequence: 51 });
const request = { paste: "sample.gif", gif: true, expected: 51 };
assert.equal(run(request).ok, true);
assert.equal(run({ ...request, expected: 49 }).ok, undefined);
assert.equal(run({ ...request, paste: "other.gif" }).ok, undefined);
board.pasteboardItems.count = 2;
assert.equal(run(request).ok, undefined);
board.pasteboardItems.count = 1;
secure = true;
assert.equal(run(request).ok, undefined);
secure = false;
board.types.push("concealed");
assert.equal(run(request).ok, undefined);
assert.equal(clicks, 1);
console.log("Synthetic macOS file paste checks passed");
