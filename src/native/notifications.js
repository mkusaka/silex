// Accessibility action names and AXCloseButton are independent of a
// notification's message. Never press the default button of a banner.
function dismiss(provider) {
    const owner = provider.owner();
    if (!owner) return 0;
    let visited = 0, count = 0;
    function scan(nodes,depth) {
        for (const node of nodes) {
            if (visited >= 256 || depth > 6) break;
            visited++;
            let preferred, fallback;
            try {
                for (const action of node.actions()) {
                    const name = action.name();
                    if (/^(Name:\s*|AX|AXNotificationCenter)?Clear( All|All)?$/.test(name)) preferred = action;
                    if (/^(Name:\s*|AX|AXNotificationCenter)?Close$/.test(name)) fallback = action;
                }
                const role = node.role();
                if (!preferred && !fallback && role === 'AXButton') {
                    const close = node.subrole() === 'AXCloseButton';
                    const label = close ? '' : node.attributes.byName('AXDescription').value();
                    if (close || label === 'Close' || label === 'Clear All')
                        fallback = node.actions().find(a=>a.name()==='AXPress');
                }
            } catch (_) {}
            const selected = preferred || fallback;
            if (selected) {
                if (!provider.current(owner)) throw Error('Notification Center changed');
                try {
                    selected.perform();
                    count++;
                    continue;
                } catch (_) {}
            }
            if (depth < 6 && visited < 256) {
                let children;
                try { children = node.uiElements(); } catch (_) { continue; }
                scan(children,depth+1);
            }
        }
    }
    scan(provider.windows(owner),0);
    return count;
}

function run() {
    ObjC.import('AppKit');
    ObjC.import('ApplicationServices');
    if (!$.AXIsProcessTrusted()) throw Error('Accessibility permission required');
    const bundle='com.apple.notificationcenterui';
    return String(dismiss({
        owner() {
            const owners=$.NSRunningApplication.runningApplicationsWithBundleIdentifier(bundle);
            if (!owners.count) return null;
            if (owners.count !== 1) throw Error('Ambiguous Notification Center');
            return owners.objectAtIndex(0);
        },
        current(owner) {
            return !owner.terminated && ObjC.unwrap(owner.bundleIdentifier)===bundle;
        },
        windows(owner) {
            if (!this.current(owner)) throw Error('Notification Center changed');
            const processes=Application('System Events').applicationProcesses.whose({unixId:Number(owner.processIdentifier)})();
            if (processes.length!==1) throw Error('Invalid Notification Center');
            return processes[0].windows();
        }
    }));
}
