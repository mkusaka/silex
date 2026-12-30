//! The JXA helper accepts one structured, identity-checked request on stdin.
use super::*;
use serde_json::json;
pub(super) fn request(change: Option<&Change>) -> Result<Snapshot> {
    let rect = |r: Rect| [r.x, r.y, r.w, r.h];
    let op=change.map(|c|json!({"pid":c.source.pid,"wid":c.source.wid,"bundle":c.source.bundle,"before":rect(c.source.frame),"after":rect(c.target)}));
    let input = json!({"launcher":std::process::id(),"move":op});
    let mut cmd = std::process::Command::new("/usr/bin/osascript");
    cmd.args(["-l", "JavaScript", "-e", include_str!("mac.js")]);
    let raw =
        crate::native::execute_bounded::<131072>(cmd, Some(input.to_string().as_bytes()), true, 5)
            .map_err(|_| "Window access failed. Check Accessibility permission and refresh.")?;
    Snapshot::parse(&raw)
}
