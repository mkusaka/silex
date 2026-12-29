// Exercise Calendar automation logic without invoking native APIs.
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const path = require("node:path");

const source = readFileSync(path.join(__dirname, "../src/agenda/create.js"), "utf8");
const createOne = Function(source + "\nreturn createOne;")();
const item = {
  calendar: "Example",
  title: "Lunch ' $()",
  location: "日本語",
  all_day: false,
  start_ms: 1870000000000,
  end_ms: 1870003600000,
};
const rows = [];
const fake = (name, writable) => ({ name: () => name, writable: () => writable, events: rows });
const app = (...calendars) => ({ calendars: () => calendars, Event: event => event });
for (const provider of [
  app(),
  app(fake("Example", false)),
  app(fake("Example", true), fake("Example", true)),
  app(fake("Another", true)),
]) {
  assert.throws(() => createOne(provider, item));
}
assert.equal(rows.length, 0);
assert.equal(createOne(app(fake("Example", true)), item), "saved");
assert.deepEqual(rows, [{
  summary: item.title,
  location: item.location,
  alldayEvent: false,
  startDate: new Date(item.start_ms),
  endDate: new Date(item.end_ms),
}]);
console.log("Five synthetic Calendar cases passed");
