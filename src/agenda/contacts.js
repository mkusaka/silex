// JavaScript for Automation. Called once from Read Contacts app.
function run() {
    const people = Application("Contacts").people();
    if (people.length > 4096) throw Error("Too many cards");
    function optional(read) {
        try { return read() || ""; } catch (_) { return ""; }
    }
    return JSON.stringify(people.map(p => ({
        FN: p.name(),
        NICKNAME: optional(() => p.nickname()),
        ORG: optional(() => p.organization()),
        TITLE: optional(() => p.jobTitle()),
        EMAIL: p.emails.value(),
        TEL: p.phones.value(),
        ADR: optional(() => p.addresses.formattedAddress()),
        BDAY: optional(() => {
            const b = p.birthDate();
            return b && (b.getMonth() + 1) + "/" + b.getDate();
        })
    })));
}
