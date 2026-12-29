// Fixed local-time window. Return meeting links without note contents.
function run() {
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    const limit = new Date(start);
    limit.setDate(start.getDate() + 90);
    const pad = n => ("0" + n).slice(-2);
    const stamp = (d, allDay) => String(d.getFullYear()) + pad(d.getMonth() + 1)
        + pad(d.getDate()) + (allDay ? "" : "T" + pad(d.getHours())
        + pad(d.getMinutes()) + pad(d.getSeconds()));
    const rows = [];
    for (const calendar of Application("Calendar").calendars()) {
        const name = calendar.name();
        const events = calendar.events.whose({_and: [
            {startDate: {_lessThan: limit}}, {endDate: {_greaterThan: start}}
        ]})();
        for (const event of events) {
            if (rows.length >= 4096) throw Error("Too many events");
            const info = event.properties();
            if (info.status === "cancelled") continue;
            rows.push({
                SUMMARY: info.summary, CATEGORIES: name, LOCATION: info.location,
                DTSTART: stamp(info.startDate, info.alldayEvent),
                DTEND: stamp(info.endDate, info.alldayEvent),
                URL: info.url,
                DESCRIPTION: ((info.description || "").match(/https:\/\/[^\s<>"']+/gi) || []).join(" ")
            });
        }
    }
    return JSON.stringify(rows);
}
