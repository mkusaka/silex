// One explicitly requested Contacts snapshot. Never return record IDs or notes.
function run() {
    if (typeof openSelected === "function") return openSelected();
    return collectContacts(null);
}

function collectContacts(visit) {
    const people = Application("Contacts").people();
    if (people.length > 4096) throw Error("Too many cards");
    function optional(read) {
        try { return read() || ""; } catch (_) { return ""; }
    }
    const clean = value => typeof value === "string" ? value.trim() : "";
    function generated(text) {
        const core = text.replace(/^(?:urn:uuid:|(?:contact|id)[-_:])/i, "")
            .replace(/^\{/, "").replace(/\}?(?::ABPerson)?$/i, "");
        if (/^(?:[a-f0-9]{16,}|[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12})$/i.test(core)) return true;
        if (/^(?:user|contact|id)[-_:]\d{8,}$/i.test(text)) return true;
        return /^[a-z0-9_-]{24,}$/i.test(text) && /[a-z]/i.test(text)
            && (text.match(/\d/g) || []).length >= 4;
    }
    const result = [];
    for (const person of people) {
        const id = clean(optional(() => person.id()));
        function name(value) {
            const text = clean(value);
            return text === id || /^(?:Unnamed Contact|\(No Name\))$/i.test(text)
                || generated(text) ? "" : text;
        }
        const EMAIL = [], TEL = [], ADR = [], seen = new Set();
        function email(value, label) {
            if (!/^[^@\s]+@[^@\s]+$/.test(value)
                || generated(value.split("@")[0].split("+")[0])
                || seen.has(value.toLowerCase())) return;
            seen.add(value.toLowerCase());
            EMAIL.push({value, label});
        }
        function collect(values, labels, add) {
            if (!Array.isArray(values)) return;
            values.forEach((item, index) => {
                const value = clean(item);
                const label = Array.isArray(labels) && labels.length === values.length
                    ? clean(labels[index]).replace(/^_\$!<(.*)>!\$_$/, "$1") : "";
                if (value) add(value, label);
            });
        }
        collect(person.emails.value(), optional(() => person.emails.label()), email);
        collect(person.phones.value(), optional(() => person.phones.label()), (value, label) => {
            if (/\d/.test(value) && !generated(value)) TEL.push({value, label});
        });
        collect(optional(() => person.addresses.formattedAddress()),
            optional(() => person.addresses.label()), (value, label) => ADR.push({value, label}));
        const raw = [optional(() => person.firstName()), optional(() => person.middleName()),
            optional(() => person.lastName())].map(clean);
        const parts = raw.map(name);
        const full = name(optional(() => person.name()));
        const nick = name(optional(() => person.nickname()));
        const org = name(optional(() => person.organization()));
        for (const text of parts.concat([nick, org, full])) email(text, "");
        const human = text => text.indexOf("@") > 0 ? "" : text;
        const FN = full.indexOf("@") < 0 && full && !raw.some((s, i) => s && !human(parts[i]))
            ? full : parts.map(human).filter(Boolean).join(" ");
        const ORG = org.indexOf(" ") >= 0 ? org : human(org);
        const NICKNAME = human(nick);
        if (!FN && !NICKNAME && !ORG && !EMAIL.length && !TEL.length) continue;
        result.push({
            FN, NICKNAME, ORG, EMAIL, TEL, ADR,
            // Keep the original order of FN. Only already-sanitized components
            // participate in exact given/family searches.
            GIVEN: human(parts[0]), FAMILY: human(parts[2]),
            TITLE: clean(optional(() => person.jobTitle())),
            BDAY: optional(() => {
                const b = person.birthDate();
                return b && Number.isFinite(b.getTime()) && (b.getMonth() + 1) + "/" + b.getDate();
            })
        });
        if (visit) visit(result[result.length - 1], person);
    }
    return visit ? "" : JSON.stringify(result);
}
