// Invoke the production scripts only inside an isolated VM with synthetic apps.
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { runInNewContext } = require("node:vm");
const assert = require("node:assert/strict");
class FixtureDate extends Date {
    constructor(...args) { super(...(args.length ? args : [2030, 10, 15, 9])); }
}
function read(name, app) {
    const script = readFileSync(join(__dirname, name.toLowerCase() + ".js"), "utf8");
    const Application = requested => {
        assert.equal(requested, name);
        return app;
    };
    return JSON.parse(runInNewContext(script + "\nrun()", {Application, Date: FixtureDate}));
}
function person(fields) {
    return {
        emails: {value: () => []},
        phones: {value: () => []},
        ...fields
    };
}
const identifier = "12345678-1234-1234-1234-123456789abc";
const cards = [
    person({
        id: () => "private-record-id",
        name: () => "山田 花子", firstName: () => "花子", lastName: () => "山田",
        emails: {
            value: () => [" Name+tag@example.test ", "name+tag@example.test",
                identifier + "+tag@example.test", "a@@b", "spaces @example.test"],
            label: () => ["_$!<Work>!$_", "", "", "", ""]
        },
        phones: {value: () => ["+1 555-0123", identifier, "no digits"], label: () => ["Home"]},
        addresses: {formattedAddress: () => ["Example Ave"], label: () => ["Office"]},
        birthDate: () => new FixtureDate(2000, 1, 29),
        notes: () => { throw Error("private"); }
    }),
    person({name: () => "Ada ada@example.test", firstName: () => "Ada",
        lastName: () => "ada@example.test", nickname: () => "@ada"}),
    person({name: () => "Unused", id: () => "Unused"}),
    person({name: () => "(No Name)"}),
    person({name: () => "Unnamed Contact"}),
    person({name: () => identifier}),
    person({name: () => "id:12345678"}),
    person({name: () => "zz123aabbccddeef445ghijjk"}),
    person({organization: () => "Example Studio"}),
    person({name: () => "only@example.test"})
];
const contacts = read("Contacts", {people: () => cards});
assert.equal(contacts.length, 4);
assert.equal(contacts[0].FN, "山田 花子");
assert.equal(contacts[0].GIVEN, "花子");
assert.equal(contacts[0].FAMILY, "山田");
assert.equal(contacts[0].BDAY, "2/29");
assert.deepEqual(contacts[0].EMAIL, [{value: "Name+tag@example.test", label: "Work"}]);
assert.deepEqual(contacts[0].TEL, [{value: "+1 555-0123", label: ""}]);
assert.deepEqual(contacts[0].ADR, [{value: "Example Ave", label: "Office"}]);
assert.equal(contacts[1].FN, "Ada");
assert.equal(contacts[1].GIVEN, "Ada");
assert.equal(contacts[1].FAMILY, "");
const masked = read("Contacts", {people: () => [person({
    id: () => "private-id", firstName: () => "private-id",
    lastName: () => identifier, organization: () => "Synthetic"
})]});
assert.equal(masked[0].GIVEN, "");
assert.equal(masked[0].FAMILY, "");
assert(!JSON.stringify(masked).includes("private-id"));
assert.equal(contacts[1].NICKNAME, "@ada");
assert.equal(contacts[1].EMAIL[0].value, "ada@example.test");
assert.equal(contacts[2].ORG, "Example Studio");
assert.equal(contacts[3].EMAIL[0].value, "only@example.test");
assert(!JSON.stringify(contacts).includes("private-record-id"));
assert.throws(() => read("Contacts", {people: () => Array(4097)}), /Too many cards/);

const today = new FixtureDate();
function day(offset, hour = 0) {
    return new FixtureDate(today.getFullYear(), today.getMonth(), today.getDate() + offset, hour);
}
function calendar(name, events) {
    return {
        name: () => name,
        events: {whose(query) {
            assert.equal(query._and[0].startDate._lessThan.getTime(), day(90).getTime());
            assert.equal(query._and[1].endDate._greaterThan.getTime(), day(0).getTime());
            return () => events.map(e => ({properties: () => e}));
        }}
    };
}
const event = {summary: "Review", startDate: day(2, 10), endDate: day(2, 11),
    description: "private notes https://meet.google.com/example"};
const schedules = [
    calendar("First", [event, {...event, status: "cancelled", summary: "No"},
        {...event, status: "Canceled", summary: "No"},
        {...event, startDate: day(-1), endDate: day(0)},
        {...event, startDate: day(90), endDate: day(91)},
        {...event, startDate: null}, {...event, startDate: day(3), endDate: day(4), alldayEvent: true}]),
    calendar("Other", [{...event, summary: "REVIEW"}, {...event, endDate: day(2, 12)}])
];
const events = read("Calendar", {calendars: () => schedules});
assert.equal(events.length, 3);
assert.equal(events[0].DESCRIPTION, "https://meet.google.com/example");
assert.equal(events[0].CATEGORIES, "First");
assert.equal(events[1].DTSTART.length, 8);
assert.equal(events[2].CATEGORIES, "Other");
assert(!JSON.stringify(events).includes("private"));
console.log("Contacts and Calendar import fixtures passed");

function showContact(items, request) {
    const script = ["contacts.js", "open_contact.js"]
        .map(file => readFileSync(join(__dirname, file), "utf8")).join("\n");
    const app = {people: () => items, activate() { this.active = true; }};
    runInNewContext(script + "\nselectCard(request, app)", {Application: () => app, app, request, Date: FixtureDate});
    assert.equal(app.active, true);
    assert.equal(app.selection.length, 1);
    assert.equal(app.selection[0], cards[0]);
}
const selected = {
    name: contacts[0].FN, organization: contacts[0].ORG, title: contacts[0].TITLE,
    emails: contacts[0].EMAIL.map(x => x.value), phones: contacts[0].TEL.map(x => x.value)
};
showContact(cards, selected);
assert.throws(() => showContact([...cards, cards[0]], selected), /Refresh Contacts/);
assert.throws(() => showContact(cards, {...selected, phones: []}), /Refresh Contacts/);
