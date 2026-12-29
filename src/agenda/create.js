// The event is data on stdin. Never evaluate template fields as script.
function createOne(app, item) {
    const matches = app.calendars().filter(c => c.name() === item.calendar);
    if (matches.length !== 1 || !matches[0].writable()) {
        throw Error("Choose one writable calendar");
    }
    const event = app.Event({
        summary: item.title,
        location: item.location,
        alldayEvent: item.all_day,
        startDate: new Date(item.start_ms),
        endDate: new Date(item.end_ms),
    });
    matches[0].events.push(event);
    return "saved";
}

function run() {
    ObjC.import("Foundation");
    const bytes = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    const item = JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, $.NSUTF8StringEncoding)));
    return createOne(Application("Calendar"), item);
}
