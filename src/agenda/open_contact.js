// Included only for an explicit Open action on a native snapshot.
function selectCard(request, app) {
    const matches = [];
    collectContacts((card, person) => {
        const values = fields => fields.map(field => field.value);
        const email = values(card.EMAIL);
        const phone = values(card.TEL);
        const name = card.FN || card.ORG || card.NICKNAME || email[0] || phone[0];
        if (request.name === name && request.organization === card.ORG &&
            request.title === card.TITLE &&
            JSON.stringify(email) === JSON.stringify(request.emails) &&
            JSON.stringify(phone) === JSON.stringify(request.phones)) matches.push(person);
    });
    if (matches.length !== 1) throw Error("Refresh Contacts");
    app.selection = matches;
    app.activate();
    return "opened";
}
function openSelected() {
    ObjC.import("Foundation");
    const data = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
    const input = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding));
    return selectCard(JSON.parse(input), Application("Contacts"));
}
