//! Single-turn, local Switchblade plugin ABI v1 host.
//! Clipboard and toast requests are previews. No OS side effects are granted.
use minicbor::{Decoder, Encoder};
use serde_json::{Value as Json, json};
use std::{
    fs::File,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use wasmi::{
    Caller, Config, Engine, Error, ExternType, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder, core::ValType,
};

const PAYLOAD: usize = 4 * 1024 * 1024;
const EVENT: u64 = 5_000_000;
const VIEW: u64 = 2_000_000;
type Wasm<T> = Result<T, Error>;

struct Pack {
    slug: String,
    version: String,
    wasm: String,
    commands: Vec<(String, String)>,
    mb: usize,
    copy: bool,
    notify: bool,
}

fn id(s: &str) -> bool {
    let alnum = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    s.bytes().next().is_some_and(alnum) && s.bytes().all(|b| alnum(b) || matches!(b, b'-' | b'_'))
}
impl Pack {
    fn parse(raw: &str) -> Result<Self, String> {
        use toml::Value;
        let m = toml::from_str::<Value>(raw).map_err(|_| "invalid manifest TOML")?;
        if m.get("schema").and_then(Value::as_integer) != Some(2)
            || m.get("abi").and_then(Value::as_integer) != Some(1)
        {
            return Err("expected schema 2, ABI 1".into());
        }
        let text = |key: &str| {
            m.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let slug = text("slug");
        let version = text("version");
        let wasm = text("wasm");
        if !id(&slug)
            || !wasm.ends_with(".wasm")
            || wasm.contains(['/', '\\', ':'])
            || wasm.starts_with('.')
        {
            return Err("expected plugin slug and local wasm filename".into());
        }
        let mut mb = 16;
        if let Some(b) = m.get("budget") {
            let b = b.as_table().ok_or("invalid budget")?;
            if let Some(n) = b.get("memory_mb") {
                mb = n
                    .as_integer()
                    .filter(|n| (16..=64).contains(n))
                    .ok_or("expected 16 to 64 MiB")? as usize;
            }
        }
        let caps = m.get("capabilities");
        let copy = matches!(
            caps.and_then(|c| c.get("clipboard"))
                .and_then(Value::as_str),
            Some("write" | "read_write")
        );
        let notify = caps.and_then(|c| c.get("notify")).and_then(Value::as_bool) == Some(true);
        let mut commands = Vec::new();
        if let Some(list) = m.get("commands") {
            for c in list.as_array().ok_or("expected command array")? {
                let name = c
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| id(s))
                    .ok_or("invalid command name")?;
                let mode = c.get("mode").and_then(Value::as_str).unwrap_or("view");
                if !matches!(mode, "view" | "no-view" | "inline")
                    || commands.iter().any(|(n, _)| n == name)
                {
                    return Err("invalid command mode or duplicate command".into());
                }
                commands.push((name.to_owned(), mode.to_owned()));
            }
        }
        if let Some(widgets) = m.get("widgets") {
            for w in widgets.as_array().ok_or("expected widgets array")? {
                let name = w
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|n| id(n))
                    .ok_or("invalid widget name")?;
                if commands.iter().any(|(n, _)| n == name) {
                    return Err("duplicate widget name".into());
                }
                commands.push((name.to_owned(), "widget".to_owned()));
            }
        }
        if commands.is_empty() {
            return Err("no commands or widgets".into());
        }
        Ok(Self {
            slug,
            version,
            wasm,
            mb,
            commands,
            copy,
            notify,
        })
    }

    fn input(&self, command: &str, arg: &str) -> Result<Vec<u8>, String> {
        let mode = &self
            .commands
            .iter()
            .find(|(name, _)| name == command)
            .ok_or("unknown plugin command")?
            .1;
        let trigger = match mode.as_str() {
            "inline" => "inline",
            "widget" => "widget",
            _ => "cmd",
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let mut e = Encoder::new(Vec::new());
        e.map(5)
            .unwrap()
            .str("tr")
            .unwrap()
            .map(3)
            .unwrap()
            .str("t")
            .unwrap()
            .str(trigger)
            .unwrap()
            .str("n")
            .unwrap()
            .str(command)
            .unwrap()
            .str("a")
            .unwrap()
            .str(arg)
            .unwrap()
            .str("pl")
            .unwrap()
            .map(2)
            .unwrap()
            .str("s")
            .unwrap()
            .str(&self.slug)
            .unwrap()
            .str("v")
            .unwrap()
            .str(&self.version)
            .unwrap()
            .str("env")
            .unwrap()
            .map(2)
            .unwrap()
            .str("p")
            .unwrap()
            .str(std::env::consts::OS)
            .unwrap()
            .str("th")
            .unwrap()
            .str("dark")
            .unwrap()
            .str("now")
            .unwrap()
            .u64(now)
            .unwrap()
            .str("mono")
            .unwrap()
            .u64(0)
            .unwrap();
        let bytes = e.into_writer();
        if bytes.len() > PAYLOAD {
            return Err("oversized plugin input".into());
        }
        Ok(bytes)
    }
}

struct Host {
    limits: StoreLimits,
    input: Vec<u8>,
    output: Vec<u8>,
    reply: Vec<u8>,
    effects: Vec<Json>,
    allow: bool,
    copy: bool,
    notify: bool,
    remaining: usize,
}
impl Host {
    fn charge(&mut self, n: usize) -> Wasm<()> {
        self.remaining = self
            .remaining
            .checked_sub(n + 64)
            .ok_or_else(|| Error::new("plugin I/O budget exhausted"))?;
        Ok(())
    }
    fn dispatch(&mut self, op: i32, payload: &[u8]) -> Wasm<i32> {
        if !self.allow {
            return Err(Error::new("host calls forbidden during pure stage"));
        }
        self.charge(payload.len())?;
        let mut d = Decoder::new(payload);
        let mut e = Encoder::new(Vec::new());
        let malformed = || Error::new("malformed plugin request");
        match op {
            61 => {
                if d.map().ok() != Some(Some(1)) || d.str().ok() != Some("n") {
                    return Err(malformed());
                }
                let n = d.u32().map_err(|_| malformed())? as usize;
                if n > 4096 {
                    return Err(Error::new("random request too large"));
                }
                self.charge(n)?;
                let mut buf = vec![0; n];
                getrandom::fill(&mut buf).map_err(|_| Error::new("random unavailable"))?;
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("b")
                    .unwrap()
                    .str("v")
                    .unwrap()
                    .bytes(&buf)
                    .unwrap();
            }
            11 | 12 | 30 if (matches!(op, 11 | 12) && self.copy) || (op == 30 && self.notify) => {
                if self.effects.len() >= 64 {
                    return Err(Error::new("too many previews"));
                }
                let mut value = None;
                for _ in 0..pairs(&mut d)? {
                    match (op, d.str().map_err(|_| malformed())?) {
                        (11 | 12, "c") => {
                            for _ in 0..pairs(&mut d)? {
                                match d.str().map_err(|_| malformed())? {
                                    "t" => value = Some(d.str().map_err(|_| malformed())?),
                                    "c" => {
                                        if d.bool().map_err(|_| malformed())? {
                                            return Err(Error::new(
                                                "concealed clipboard previews are disabled",
                                            ));
                                        }
                                    }
                                    _ => skip(&mut d)?,
                                }
                            }
                        }
                        (30, "m") => value = Some(d.str().map_err(|_| malformed())?),
                        _ => skip(&mut d)?,
                    }
                }
                if d.position() != payload.len() {
                    return Err(malformed());
                }
                let kind = match op {
                    11 => "copy",
                    12 => "paste",
                    _ => "toast",
                };
                let preview = sanitized(value.ok_or_else(malformed)?);
                self.effects.push(json!({"kind":kind,"text":preview}));
                if op == 12 {
                    e.map(2)
                        .unwrap()
                        .str("t")
                        .unwrap()
                        .str("req")
                        .unwrap()
                        .str("i")
                        .unwrap()
                        .u64(self.effects.len() as u64)
                        .unwrap();
                } else {
                    e.map(1).unwrap().str("t").unwrap().str("ok").unwrap();
                }
            }
            _ => {
                e.map(2)
                    .unwrap()
                    .str("t")
                    .unwrap()
                    .str("err")
                    .unwrap()
                    .str("e")
                    .unwrap()
                    .map(1)
                    .unwrap()
                    .str("k")
                    .unwrap()
                    .str("denied")
                    .unwrap();
            }
        }
        self.reply = e.into_writer();
        Ok(self.reply.len() as i32)
    }
}
fn memory(c: &Caller<'_, Host>) -> Wasm<Memory> {
    c.get_export("memory")
        .and_then(|v| v.into_memory())
        .ok_or_else(|| Error::new("missing memory"))
}

fn transfer(mut c: Caller<'_, Host>, ptr: u32, len: u32, reply: bool) -> Wasm<i32> {
    let (mem, state) = memory(&c)?.data_and_store_mut(&mut c);
    let n = (len as usize).min(if reply {
        state.reply.len()
    } else {
        state.input.len()
    });
    state.charge(n)?;
    if n > 0 {
        let src = if reply { &state.reply } else { &state.input };
        let dst = mem
            .get_mut(ptr as usize..)
            .and_then(|s| s.get_mut(..n))
            .ok_or_else(|| Error::new("invalid guest buffer"))?;
        dst.copy_from_slice(&src[..n]);
    }
    Ok(n as i32)
}
fn bytes(mem: &[u8], ptr: u32, len: u32) -> Wasm<&[u8]> {
    if len == 0 {
        return Ok(&[]);
    }
    if len as usize > PAYLOAD {
        return Err(Error::new("plugin payload too large"));
    }
    mem.get(ptr as usize..)
        .and_then(|s| s.get(..len as usize))
        .ok_or_else(|| Error::new("invalid guest buffer"))
}
fn linker(engine: &Engine) -> Result<Linker<Host>, wasmi::errors::LinkerError> {
    let mut l = Linker::new(engine);
    l.func_wrap(
        "env",
        "plugin_input_read",
        |c: Caller<'_, Host>, p: u32, n: u32| transfer(c, p, n, false),
    )?;
    l.func_wrap(
        "env",
        "plugin_host_reply",
        |c: Caller<'_, Host>, p: u32, n: u32| transfer(c, p, n, true),
    )?;
    l.func_wrap(
        "env",
        "plugin_output_write",
        |mut c: Caller<'_, Host>, p: u32, n: u32| -> Wasm<()> {
            let (mem, state) = memory(&c)?.data_and_store_mut(&mut c);
            let buf = bytes(mem, p, n)?;
            state.charge(buf.len())?;
            state.output = buf.to_vec();
            Ok(())
        },
    )?;
    l.func_wrap(
        "env",
        "plugin_host_call",
        |mut c: Caller<'_, Host>, op: i32, p: u32, n: u32| -> Wasm<i32> {
            let (mem, state) = memory(&c)?.data_and_store_mut(&mut c);
            state.dispatch(op, bytes(mem, p, n)?)
        },
    )?;
    Ok(l)
}
fn validate(module: &Module, mb: usize) -> Result<(), String> {
    use ValType::{I32, I64};
    let Some(ExternType::Memory(mem)) = module.get_export("memory") else {
        return Err("missing memory export".into());
    };
    if mem.minimum() > mb as u64 * 16 {
        return Err("memory exceeds plugin budget".into());
    }
    let check = |ty: &ExternType, params: &[ValType], results: &[ValType]| {
        ty.func()
            .is_some_and(|f| f.params() == params && f.results() == results)
    };
    for (name, params, result) in [
        ("plugin_abi_version", &[][..], I32),
        ("plugin_init", &[I32][..], I64),
        ("plugin_update", &[I64, I32][..], I32),
        ("plugin_view", &[I64, I32][..], I32),
    ] {
        if !module
            .get_export(name)
            .is_some_and(|ty| check(&ty, params, &[result]))
        {
            return Err(format!("missing or invalid export {name}"));
        }
    }
    for import in module.imports() {
        let ty = import.ty();
        if import.module() != "env"
            || !match import.name() {
                "plugin_input_read" | "plugin_host_reply" => check(ty, &[I32, I32], &[I32]),
                "plugin_output_write" => check(ty, &[I32, I32], &[]),
                "plugin_host_call" => check(ty, &[I32, I32, I32], &[I32]),
                _ => false,
            }
        {
            return Err("unknown plugin import or signature".into());
        }
    }
    Ok(())
}

fn sanitized(value: &str) -> String {
    value.chars().filter(|c|!c.is_control()&&!matches!(*c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}')).take(2048).collect()
}

fn invalid() -> Error {
    Error::new("invalid plugin CBOR")
}
fn pairs(d: &mut Decoder<'_>) -> Wasm<u64> {
    d.map()
        .ok()
        .flatten()
        .filter(|&n| n <= 128)
        .ok_or_else(invalid)
}
fn skip(d: &mut Decoder<'_>) -> Wasm<()> {
    d.skip().map_err(|_| invalid())
}

fn read_items(d: &mut Decoder<'_>, items: &mut Vec<Json>, sections: bool) -> Wasm<()> {
    let n = d
        .array()
        .ok()
        .flatten()
        .filter(|&n| n <= 4096)
        .ok_or_else(invalid)?;
    for _ in 0..n {
        let mut item = json!({});
        for _ in 0..pairs(d)? {
            match d.str().map_err(|_| invalid())? {
                "it" if sections => read_items(d, items, false)?,
                k @ ("t" | "s" | "cp") if !sections => {
                    let name = match k {
                        "t" => "title",
                        "s" => "subtitle",
                        _ => "completion",
                    };
                    item[name] = json!(sanitized(d.str().map_err(|_| invalid())?));
                }
                _ => skip(d)?,
            }
        }
        if !sections && items.len() < 128 {
            items.push(item);
        }
    }
    Ok(())
}

fn execute(module: &Module, p: &Pack, input: Vec<u8>, query: Option<&str>) -> Wasm<Json> {
    let engine = module.engine();
    let limits = StoreLimitsBuilder::new()
        .memory_size(p.mb * 1024 * 1024)
        .table_elements(65536)
        .tables(1)
        .memories(1)
        .instances(1)
        .trap_on_grow_failure(true)
        .build();
    let host = Host {
        limits,
        input: Vec::new(),
        output: Vec::new(),
        reply: Vec::new(),
        effects: Vec::new(),
        allow: false,
        copy: p.copy,
        notify: p.notify,
        remaining: PAYLOAD * 4,
    };
    let mut store = Store::new(engine, host);
    store.limiter(|s| &mut s.limits);
    store.set_fuel(EVENT)?;
    let instance = linker(engine)?
        .instantiate(&mut store, module)?
        .start(&mut store)?;
    let mem = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| Error::new("missing guest memory"))?;
    let result = (|| {
        if instance.get_export(&store, "__wasm_call_ctors").is_some() {
            instance
                .get_typed_func::<(), ()>(&store, "__wasm_call_ctors")?
                .call(&mut store, ())?;
        }
        let abi = instance
            .get_typed_func::<(), i32>(&store, "plugin_abi_version")?
            .call(&mut store, ())?;
        if abi != 1 {
            return Err(Error::new("unsupported plugin ABI"));
        }
        let n = input.len() as i32;
        store.set_fuel(EVENT)?;
        store.data_mut().input = input;
        store.data_mut().allow = true;
        let handle = instance
            .get_typed_func::<i32, i64>(&store, "plugin_init")?
            .call(&mut store, n)?;
        if handle == 0 {
            return Err(Error::new("plugin init failed"));
        }
        let used = EVENT - store.get_fuel()?;
        let mut update_fuel = 0;
        if let Some(q) = query {
            let mut data = Encoder::new(Vec::new());
            data.map(2)
                .unwrap()
                .str("t")
                .unwrap()
                .str("query")
                .unwrap()
                .str("q")
                .unwrap()
                .str(q)
                .unwrap();
            let event = data.into_writer();
            let len = event.len();
            if len > PAYLOAD {
                return Err(Error::new("query event too large"));
            }
            store.data_mut().input = event;
            store.data_mut().output.clear();
            store.data_mut().reply.clear();
            store.set_fuel(EVENT)?;
            let status = instance
                .get_typed_func::<(i64, i32), i32>(&store, "plugin_update")?
                .call(&mut store, (handle, len as i32))?;
            if !matches!(status, 0 | 1) {
                return Err(Error::new("plugin update failed"));
            }
            update_fuel = EVENT - store.get_fuel()?;
        }
        store.data_mut().allow = false;
        store.data_mut().input.clear();
        store.data_mut().reply.clear();
        store.data_mut().output.clear();
        store.set_fuel(VIEW)?;
        let status = instance
            .get_typed_func::<(i64, i32), i32>(&store, "plugin_view")?
            .call(&mut store, (handle, 0))?;
        if status != 0 {
            return Err(Error::new("plugin view failed"));
        }
        let mut d = Decoder::new(&store.data().output);
        let mut view = None;
        let mut items = Vec::new();
        let mut metadata = json!({});
        for _ in 0..pairs(&mut d)? {
            match d.str().map_err(|_| invalid())? {
                "t" => view = Some(d.str().map_err(|_| invalid())?),
                "it" => read_items(&mut d, &mut items, false)?,
                "sc" => read_items(&mut d, &mut items, true)?,
                k @ ("ti" | "er" | "v" | "ph") => {
                    let name = match k {
                        "ti" => "title",
                        "er" => "error",
                        "v" => "value",
                        _ => "placeholder",
                    };
                    metadata[name] = json!(sanitized(d.str().map_err(|_| invalid())?));
                }
                _ => skip(&mut d)?,
            }
        }
        let view = view
            .filter(|s| {
                matches!(
                    *s,
                    "none" | "list" | "grid" | "detail" | "form" | "inline" | "widget"
                )
            })
            .ok_or_else(|| Error::new("unrecognized plugin view"))?;
        if d.position() != store.data().output.len() {
            return Err(Error::new("trailing view data"));
        }
        Ok(
            json!({"slug":p.slug,"view":view,"items":items,"metadata":metadata,"previews":store.data().effects,
            "init_fuel":used,"update_fuel":update_fuel,"view_fuel":VIEW-store.get_fuel()?}),
        )
    })();
    mem.data_mut(&mut store).fill(0);
    result
}

fn bounded_read(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= max)
    {
        return Err("missing or oversized plugin file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
        .map_err(|_| "cannot read plugin file")?;
    if bytes.len() as u64 > max {
        return Err("oversized plugin file".into());
    }
    Ok(bytes)
}
fn engine() -> Engine {
    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    Engine::new(&cfg)
}

pub fn cli(args: &[String]) -> Result<String, String> {
    let (dir, run) = match args {
        [op, dir] if op == "validate" => (dir, None),
        [op, dir, name, rest @ ..] if op == "run" => (dir, Some((name, rest.join(" ")))),
        _ => return Err("expected plugin validate DIR or plugin run DIR NAME [ARG]".into()),
    };
    let dir = Path::new(dir);
    let raw = bounded_read(&dir.join("switchblade.toml"), 1024 * 1024)?;
    let p = Pack::parse(std::str::from_utf8(&raw).map_err(|_| "non-UTF-8 plugin manifest")?)?;
    let bytes = bounded_read(&dir.join(&p.wasm), 16 * 1024 * 1024)?;
    if !bytes.starts_with(b"\0asm") {
        return Err("expected a binary WebAssembly module".into());
    }
    let module = Module::new(&engine(), bytes)
        .map_err(|e| format!("invalid or unsupported WASM module: {e}"))?;
    validate(&module, p.mb)?;
    if let Some((name, arg)) = run {
        let input = p.input(name, &arg)?;
        execute(
            &module,
            &p,
            input,
            p.commands
                .iter()
                .any(|(n, m)| n == name && m == "inline")
                .then_some(arg.as_str()),
        )
        .map(|j| j.to_string())
        .map_err(|e| format!("plugin stopped: {e}"))
    } else {
        Ok(json!({"slug":p.slug,"abi":1,"memory_mb":p.mb,"commands":p.commands,"clipboard_preview":p.copy,"notification_preview":p.notify}).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = r#"schema=2
abi=1
slug="test"
version="1"
wasm="plugin.wasm"
[capabilities]
notify=true
[[commands]]
name="show"
mode="no-view"
"#;
    const GUEST: &str = r#"(module
        (import "env" "plugin_input_read" (func $read (param i32 i32) (result i32)))
        (import "env" "plugin_output_write" (func $write (param i32 i32)))
        (import "env" "plugin_host_call" (func $call (param i32 i32 i32) (result i32)))
        (import "env" "plugin_host_reply" (func $reply (param i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "\a1\61t\64none")
        (data (i32.const 16) "\a1\61m\62hi")
        (func (export "plugin_abi_version") (result i32) i32.const 1)
        (func (export "plugin_init") (param i32) (result i64)
            i32.const 32 local.get 0 call $read drop
            i32.const 30 i32.const 16 i32.const 6 call $call drop
            i32.const 32 i32.const 16 call $reply drop
            i64.const 1)
        (func (export "plugin_update") (param i64 i32) (result i32) i32.const 0)
        (func (export "plugin_view") (param i64 i32) (result i32)
            i32.const 0 i32.const 8 call $write i32.const 0))"#;
    fn run(wat: &str, raw: &str) -> Result<Json, String> {
        let p = Pack::parse(raw)?;
        let m = Module::new(&engine(), wat).unwrap();
        validate(&m, p.mb)?;
        execute(&m, &p, p.input("show", "")?, Some("query")).map_err(|e| e.to_string())
    }
    #[test]
    fn call_permission_and_cbor_view() {
        let j = run(GUEST, SAMPLE).unwrap();
        assert_eq!(j["view"], "none");
        assert_eq!(j["previews"][0]["text"], "hi");
        let denied = run(GUEST, &SAMPLE.replace("true", "false")).unwrap();
        assert_eq!(denied["previews"], json!([]));
    }
    #[test]
    fn enforce_limits() {
        assert!(Pack::parse(&SAMPLE.replace("plugin.wasm", "../bad.wasm")).is_err());
        assert!(Pack::parse(&format!("{SAMPLE}\n[budget]\nmemory_mb=999")).is_err());
        assert!(run(&GUEST.replace("memory\") 1", "memory\") 300"), SAMPLE).is_err());
        assert!(
            run(
                &GUEST.replace("i64.const 1", "(loop br 0) i64.const 1"),
                SAMPLE
            )
            .is_err()
        );
        assert!(
            run(
                &GUEST.replace("i32.const 8 call $write", "i32.const -1 call $write"),
                SAMPLE
            )
            .is_err()
        );
        assert!(
            run(
                &GUEST.replace("i64.const 1", "i32.const 300 memory.grow drop i64.const 1"),
                SAMPLE
            )
            .is_err()
        );
    }
    #[test]
    fn pure_view_and_import_types() {
        assert!(
            run(
                &GUEST.replace(
                    "i32.const 8 call $write",
                    "i32.const 8 i32.const 0 call $call drop"
                ),
                SAMPLE
            )
            .is_err()
        );
        assert!(run(&GUEST.replace("plugin_host_reply", "unknown"), SAMPLE).is_err());
        assert!(run(&GUEST.replace("plugin_view", "other_export"), SAMPLE).is_err());
    }

    #[test]
    #[ignore = "requires built, unmodified Switchblade v0.1.3 sample modules"]
    fn upstream_samples() {
        let root = std::env::var_os("SILEX_PLUGIN_FIXTURES")
            .expect("set SILEX_PLUGIN_FIXTURES to the built plugins directory");
        let invoke = |name: &str, command: &str, extra: &str| {
            let dir = Path::new(&root).join(name).to_string_lossy().into_owned();
            let args = ["run".to_owned(), dir, command.into(), extra.into()];
            let result = cli(&args).unwrap();
            serde_json::from_str::<Json>(&result).unwrap()
        };
        let coin = invoke("coin-flip", "flip", "");
        assert_eq!(coin["view"], "none");
        assert_eq!(coin["previews"][0]["kind"], "copy");
        assert!(matches!(
            coin["previews"][0]["text"].as_str(),
            Some("Heads" | "Tails")
        ));
        assert_eq!(coin["previews"][1]["kind"], "toast");
        let list = invoke("uuid", "generate", "");
        assert_eq!(list["view"], "list");
        let rows = list["items"].as_array().unwrap();
        assert_eq!(rows.len(), 8);
        for item in rows {
            let bytes = item["title"].as_str().unwrap().as_bytes();
            assert_eq!(bytes.len(), 36);
            assert_eq!(bytes[14], b'4');
            assert!(matches!(bytes[19], b'8' | b'9' | b'a' | b'b'));
        }
        let inline = invoke("uuid", "inline", "uuid");
        assert_eq!(inline["view"], "inline");
        assert_eq!(inline["items"].as_array().unwrap().len(), 1);
        let paste = invoke("uuid", "paste", "");
        assert_eq!(paste["previews"][0]["kind"], "paste");
        assert_eq!(paste["view"], "none");
        for (name, command, kind) in [
            ("hackernews", "top", "list"),
            ("hackernews", "top-story", "widget"),
            ("github", "prs", "list"),
        ] {
            let offline = invoke(name, command, "");
            assert_eq!(offline["view"], kind);
            assert!(
                offline["metadata"]["error"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
            );
        }
    }
}
