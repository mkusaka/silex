// Run the embedded JXA program only against synthetic bridge objects.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const rust = fs.readFileSync(path.join(__dirname, "../src/browser.rs"), "utf8");
const source = rust.split('const MAC: &str = r#"')[1].split('"#;')[0];
const program = Function("$", "ObjC", "Application", source + "\nreturn run()");
const bridge = {
  import() {},
  unwrap: value => value,
  deepUnwrap: value => value,
};
let input;
const app = {
  localizedName: "Test Browser",
  bundleIdentifier: "com.apple.Safari",
  activationPolicy: 0,
  processIdentifier: 100,
};
const $ = {
  NSFileHandle: { fileHandleWithStandardInput: {} },
  NSString: { alloc: { initWithDataEncoding: () => JSON.stringify(input) } },
  CGWindowListCopyWindowInfo: () => [],
  NSWorkspace: { sharedWorkspace: { runningApplications: {
    count: 1, objectAtIndex: () => app,
  } } },
};
const attributes = values => ({ byName: key => ({ value: () => values[key] }) });
let clicked = 0;
const enabled = {
  name: () => "Show Grid",
  enabled: () => true,
  menus: () => [],
  attributes: attributes({
    AXMenuItemCmdChar: "G", AXMenuItemCmdModifiers: 1, AXMenuItemMarkChar: "✓",
  }),
  click: () => clicked++,
};
const disabled = { ...enabled, name: () => "Unavailable", enabled: () => false };
const submenu = {
  name: () => "Guides", enabled: () => true,
  menus: () => [{ menuItems: () => [enabled, disabled] }],
};
const front = {
  menuBars: [{ menuBarItems: () => [null, {
    name: () => "View",
    menus: [{ menuItems: () => [submenu] }],
  }] }],
  windows: () => [{
    name: () => "Synthetic Window",
    attributes: attributes({ AXMinimized: true }),
  }],
};
const events = { applicationProcesses: { whose: () => [front] } };
let closed = 0;
const page = {
  name: () => "Fixture",
  url: () => "https://example.invalid/",
  index: () => 1,
  close: () => closed++,
};
const safari = {
  running: () => true,
  windows: () => [{ tabs: () => [page], currentTab: page }],
};
function run(mode, row = null, op = "list") {
  input = { mode, row, op, pid: 200 };
  return JSON.parse(program($, bridge, name => name === "System Events" ? events : safari));
}
const menu = run("menus");
assert.equal(menu.length, 2);
assert.equal(menu[0].title, "View › Guides › Show Grid");
assert.equal(menu[0].shortcut, "Shift Cmd G");
assert.equal(menu[0].checked, true);
assert.equal(menu[1].enabled, false);
assert.throws(() => run("menus", menu[1], "invoke"), /Disabled/);
assert.equal(run("menus", { ...menu[0], shortcut: "Cmd G" }, "invoke").ok, false);
assert.equal(clicked, 0);
assert.equal(run("menus", menu[0], "invoke").ok, true);
assert.equal(clicked, 1);
const [win] = run("windows");
assert.equal(win.minimized, true);
assert.equal(run("windows", { ...win, minimized: false }, "focus").ok, false);
const [tab] = run("tabs");
assert.equal(tab.active, true);
assert.equal(run("save-tab")[0].url, page.url());
assert.equal(run("tabs", { ...tab, url: "https://changed.invalid/" }, "close").ok, false);
assert.equal(closed, 0);
assert.equal(run("tabs", tab, "close").ok, true);
assert.equal(closed, 1);
console.log("Synthetic macOS tab, window and menu checks passed");
