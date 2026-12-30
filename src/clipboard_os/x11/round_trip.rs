use super::*;
use x11rb::{
    protocol::xproto::{EventMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent},
    wrapper::ConnectionExt as _,
};

#[test]
#[ignore = "requires a fresh isolated Xvfb server"]
fn x11_clipboard_round_trip() -> Result<()> {
    assert_eq!(std::env::var("SILEX_TEST_XVFB").as_deref(), Ok("1"));
    let fixture = Reader::open()?;
    assert_eq!(fixture.owner()?, NONE, "requires an empty Xvfb clipboard");
    let conn = &fixture.conn;
    let timestamp = conn.intern_atom(false, b"TIMESTAMP")?.reply()?.atom;
    let targets = conn.intern_atom(false, b"TARGETS")?.reply()?.atom;
    let text = conn.intern_atom(false, b"UTF8_STRING")?.reply()?.atom;
    let secret = conn
        .intern_atom(false, b"x-kde-passwordManagerHint")?
        .reply()?
        .atom;
    conn.change_property8(
        PropMode::REPLACE,
        fixture.window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"fixture\0SilexFixture\0",
    )?
    .check()?;
    conn.set_selection_owner(fixture.window, fixture.clipboard, CURRENT_TIME)?
        .check()?;
    assert_eq!(fixture.owner()?, fixture.window);
    let seq = |stamp: u64| (u64::from(fixture.window) << 32) | stamp;
    let expected = seq(7);
    let baseline = seq(6);
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = done.clone();
    let server = std::thread::spawn(move || {
        let mut payload_reads = 0;
        let mut advertised = 0;
        let deadline = Instant::now() + Duration::from_secs(10);
        let conn = &fixture.conn;
        while !flag.load(std::sync::atomic::Ordering::Relaxed) && Instant::now() < deadline {
            let Some(Event::SelectionRequest(req)) = conn.poll_for_event().unwrap() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            assert_eq!(req.owner, fixture.window);
            assert_eq!(req.selection, fixture.clipboard);
            if req.target == timestamp {
                conn.change_property32(
                    PropMode::REPLACE,
                    req.requestor,
                    req.property,
                    AtomEnum::INTEGER,
                    &[7],
                )
                .unwrap();
            } else if req.target == targets {
                advertised += 1;
                let mut types = vec![timestamp, text, targets];
                if advertised > 1 {
                    types.push(secret);
                }
                conn.change_property32(
                    PropMode::REPLACE,
                    req.requestor,
                    req.property,
                    AtomEnum::ATOM,
                    &types,
                )
                .unwrap();
            } else {
                assert_eq!(req.target, text);
                payload_reads += 1;
                conn.change_property8(
                    PropMode::REPLACE,
                    req.requestor,
                    req.property,
                    text,
                    b"sample",
                )
                .unwrap();
            }
            conn.send_event(
                false,
                req.requestor,
                EventMask::NO_EVENT,
                SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: req.time,
                    requestor: req.requestor,
                    selection: req.selection,
                    target: req.target,
                    property: req.property,
                },
            )
            .unwrap();
            conn.flush().unwrap();
        }
        (advertised, payload_reads)
    });
    let request = |source: &str, sequence: Option<u64>| {
        Reader::open()?.read(&json!({"source":source,"sequence":sequence}))
    };
    assert_eq!(request("Other", Some(baseline))?["sequence"], 0);
    assert_eq!(request("SilexFixture", None)?["sequence"], expected);
    assert_eq!(request("SilexFixture", Some(expected))?["concealed"], true);
    let changed = request("SilexFixture", Some(baseline))?;
    assert_eq!(changed["text"], "sample");
    assert_eq!(changed["sequence"], expected);
    assert_eq!(request("SilexFixture", Some(baseline))?["concealed"], true);
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(server.join().unwrap(), (2, 1));
    Ok(())
}
