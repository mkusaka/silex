//! Active browser and desktop integrations. Reads only on an explicit command.
//! No browser database, debugger, accessibility keystrokes or private profile access.
use crate::{Launcher, productivity};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use url::Url;

const LIMIT: usize = 1024 * 1024;
const MAX_ITEMS: usize = 512;
const UNAVAILABLE: &str = "Desktop integration unavailable. Check app permissions and refresh.";
const STALE: &str = "The selected item changed. Refresh and try again.";

#[derive(Clone, Debug)]
pub struct Item {
    pub title: String,
    pub app: String,
    pub url: String,
    pub active: bool,
    mode: String,
    identity: Value,
}

/// A launch-time PID and bundle must agree with a unique retained window
/// identity. Never match on an app label, a document title or a list index.
pub fn window_pair(
    items: &[Item],
    selected: &Item,
    pid: u32,
    bundle: &str,
) -> Option<crate::windows::layouts::PairRequest> {
    if selected.mode != "windows"
        || selected.minimized()
        || !selected.enabled()
        || !items.iter().any(|row| std::ptr::eq(row, selected))
    {
        return None;
    }
    crate::windows::layouts::PairRequest::resolve(
        items
            .iter()
            .filter(|row| row.mode == "windows")
            .map(|row| &row.identity),
        &selected.identity,
        pid,
        bundle,
    )
}

impl Item {
    /// Windows exposes focus and close through different accessibility
    /// controls. An unavailable URL says nothing about either capability.
    pub fn can_close(&self) -> bool {
        matches!(self.mode.as_str(), "tabs" | "windows")
            && self.enabled()
            && self.identity["can_close"] != false
    }
    pub fn minimized(&self) -> bool {
        self.mode == "windows" && self.identity["minimized"] == true
    }
    pub fn enabled(&self) -> bool {
        self.identity["enabled"] != false
    }
    pub fn checked(&self) -> bool {
        self.mode == "menus" && self.identity["checked"] == true
    }
    /// Menu shortcuts are display labels only. Never replay the combination.
    pub fn shortcut(&self) -> Option<&str> {
        let key = self.identity["shortcut"].as_str()?.trim();
        (self.mode == "menus"
            && !key.is_empty()
            && key.len() <= 48
            && !key.chars().any(char::is_control))
        .then_some(key)
    }
}

fn page(raw: &str) -> Option<Url> {
    if raw.len() > 8192 || raw.contains(['{', '}', '\\']) || raw.contains(char::is_control) {
        return None;
    }
    let parsed = Url::parse(raw).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then_some(parsed)
}

fn parse(mode: &str, data: Value) -> Result<Vec<Item>, String> {
    let rows = data.as_array().ok_or(UNAVAILABLE)?;
    if rows.len() > MAX_ITEMS {
        return Err("Too many desktop items".into());
    }
    Ok(rows
        .iter()
        .filter_map(|row| {
            let title = row["title"].as_str()?;
            let app = row["app"].as_str()?;
            let url = row["url"].as_str().unwrap_or("");
            if app.is_empty()
                || title.len() > 4096
                || app.len() > 256
                || title.contains(char::is_control)
                || app.contains(char::is_control)
            {
                return None;
            }
            if mode == "save-tab" && page(url).is_none() {
                return None;
            }
            let url = if page(url).is_some() { url } else { "" };
            Some(Item {
                title: title.into(),
                app: app.into(),
                url: url.into(),
                active: row["active"] == true,
                mode: mode.to_string(),
                identity: row.clone(),
            })
        })
        .collect())
}

fn demo(mode: &str) -> Value {
    match mode {
        "tabs" => json!([
        {"app":"Brave Browser","title":"Pull request #482 — Open Browser Tabs — anomalyco/switchblade","url":"https://github.com/anomalyco/switchblade/pull/482"},
        {"app":"Brave Browser","title":"Blood Language Guide — Ownership, Effects & Zero-Copy ABI","url":"https://blood-lang.dev/guide/ownership","active":true},
        {"app":"Brave Browser","title":"Metal Best Practices — Resource Storage Modes","url":"https://developer.apple.com/documentation/metal/resource-storage-modes"},
        {"app":"Safari","title":"ENG-1042 — Ship live browser tab search","url":"https://linear.app/acme/issue/ENG-1042"},
        {"app":"Safari","title":"Switchblade — Tabs Preview","url":"http://localhost:5173/tabs","active":true},
        {"app":"Safari","title":"Rust Ownership Explained — A Deep Dive","url":"https://www.youtube.com/watch?v=ownership-talk"}
        ]),
        "windows" => {
            json!([
                {"app":"Terminal","title":"Switchblade — zsh","active":true,"pid":2001,
                    "pair":{"wid":101,"bundle":"com.apple.Terminal","frame":[0,25,720,805],"only":true}},
                {"app":"Safari","title":"Design Tokens — Documentation","pid":2002,
                    "pair":{"wid":102,"bundle":"com.apple.Safari","frame":[720,25,720,402],"only":true}},
                {"app":"Notes","title":"Release Checklist","pid":2003,
                    "pair":{"wid":103,"bundle":"com.apple.Notes","frame":[720,427,720,403],"only":true}},
                {"app":"Terminal","title":"Logs — tail -f"},
                {"app":"Music","title":"Focus Playlist","minimized":true}
            ])
        }
        "menus" => {
            json!(
                [
                    "File › New Canvas",
                    "File › Open…",
                    "File › Save",
                    "File › Export › PDF…",
                    "File › Export › PNG Image…",
                    "File › Revert to Saved",
                    "Edit › Undo",
                    "Edit › Find › Find…",
                    "View › Show Grid",
                    "Window › Minimize"
                ]
                .into_iter().zip(["Ctrl N","Ctrl O","Ctrl S","Shift Ctrl E","","","Ctrl Z","Ctrl F","Ctrl G","Ctrl M"])
                .enumerate().map(|(index,(title,key))| json!({"app":"Sketchpad","title":title,
                    "shortcut":if cfg!(target_os="macos"){key.replace("Ctrl","Cmd")}else{key.to_owned()},
                    "enabled":!matches!(index,5|6),"checked":index==8
                })).collect::<Vec<_>>()
            )
        }
        _ => {
            json!([{"app":"Brave Browser","title":"anomalyco/switchblade — GitHub","url":"https://github.com/anomalyco/switchblade","active":true}])
        }
    }
}

pub fn rank(rows: &[Item], query: &str) -> Vec<usize> {
    let lower = query.to_lowercase();
    let terms = lower.split_whitespace().collect::<Vec<_>>();
    if terms.is_empty() {
        return (0..rows.len()).collect();
    }
    let mut scores = Vec::new();
    'outer: for (i, row) in rows.iter().enumerate() {
        let (title, app, url) = (
            row.title.to_lowercase(),
            row.app.to_lowercase(),
            row.url.to_lowercase(),
        );
        let host = page(&url)
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_default();
        let mut all = true;
        let mut score = if row.active { 10i64 } else { 0 };
        for &term in &terms {
            let owner = app.contains(term);
            if owner {
                score += 6
            }
            if title.contains(term) {
                score += 40;
                continue;
            }
            all = false;
            if host.contains(term) {
                score += 12
            } else if url.contains(term) {
                score += 4
            } else if !owner {
                continue 'outer;
            }
        }
        if all {
            score += 30
        }
        scores.push((-score, i));
    }
    scores.sort_unstable();
    scores.into_iter().map(|(_, i)| i).collect()
}

fn slug(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .take(14)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn suggested(
    raw: &str,
    title: &str,
    existing: &[(String, String, String)],
) -> Result<(String, String), String> {
    let url = page(raw).ok_or("Only HTTP and HTTPS pages can be saved")?;
    let host = url.host_str().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let parts: Vec<_> = host.split('.').collect();
    let base = match parts.as_slice() {
        ["docs" | "app" | "mail" | "news" | "m", x, _, ..] => *x,
        [first, ..] => *first,
        _ => "",
    };
    let mut title = title.trim();
    for suffix in [
        " - Brave",
        " — Brave",
        " - Google Chrome",
        " — Safari",
        " - Safari",
        " - Arc",
        " - Microsoft Edge",
        " - Vivaldi",
        " - Orion",
        " - Chromium",
        " - Dia",
    ] {
        if let Some(t) = title.strip_suffix(suffix) {
            title = t.trim();
            break;
        }
    }
    let name = if title.is_empty() {
        host.to_owned()
    } else if title.len() > 48 {
        format!("{}…", &title[..title.floor_char_boundary(47)])
    } else {
        title.to_owned()
    };
    let tail = slug(
        url.path()
            .split('/')
            .rev()
            .find(|s| (2..=20).contains(&s.len()))
            .unwrap_or(""),
    );
    let key = if matches!(host, "github.com" | "linear.app" | "notion.so") && tail.len() >= 2 {
        tail
    } else if base.len() >= 2 {
        slug(base)
    } else {
        slug(title)
    };
    let key = if key.is_empty() { "link".into() } else { key };
    for n in 1..=999 {
        let option = if n == 1 {
            key.clone()
        } else {
            format!("{key}{n}")
        };
        if !existing
            .iter()
            .any(|(k, _, _)| k.eq_ignore_ascii_case(&option))
        {
            return Ok((option, name));
        }
    }
    Err("Choose a different keyword".into())
}

pub fn suggestion(app: &Launcher, row: &Item) -> Result<(String, String), String> {
    let links = if app.demo {
        productivity::builtins()
    } else {
        productivity::quicklinks(&app.home.join("config"))
    };
    suggested(&row.url, &row.title, &links)
}

pub fn save_page(
    app: &mut Launcher,
    row: &Item,
    keyword: &str,
    name: &str,
) -> Result<Value, String> {
    if app.demo {
        return Err("profile writes disabled in demo".into());
    }
    let (suggested_kw, suggested_name) = suggestion(app, row)?;
    let kw = if keyword.trim().is_empty() {
        &suggested_kw
    } else {
        keyword.trim()
    };
    let title = if name.trim().is_empty() {
        &suggested_name
    } else {
        name.trim()
    };
    if kw.len() > 128
        || kw.contains(char::is_control)
        || title.contains(char::is_control)
        || title.len() > 4096
    {
        return Err("Invalid name or keyword".into());
    }
    let config = app.home.join("config");
    if productivity::quicklinks(&config)
        .iter()
        .any(|(k, _, _)| k.eq_ignore_ascii_case(kw))
    {
        return Err("Keyword already in use".into());
    }
    productivity::cli(
        &[
            "quicklinks".into(),
            "set".into(),
            kw.into(),
            title.into(),
            row.url.clone(),
        ],
        &config,
    )?;
    let mode = app.mode.clone();
    *app = Launcher::new(app.home.clone(), false);
    app.set_mode(&mode)?;
    Ok(
        json!({"keyword":kw,"name":title,"url":row.url,"app":"","symbol":"globe","takes_query":false,"builtin":false}),
    )
}

pub fn active_tab(app: &Launcher) -> Result<Value, String> {
    let row = snapshot("save-tab", app.demo)?.into_iter().next();
    Ok(if let Some(row) = row {
        json!({"found":true,"url":row.url,"title":row.title,"browser":row.app})
    } else {
        json!({"found":false,"url":"","title":"","browser":""})
    })
}

pub fn save_tab(app: &mut Launcher, keyword: &str, name: &str) -> Result<Value, String> {
    if app.demo {
        return Err("profile writes disabled in demo".into());
    }
    let row = snapshot("save-tab", false)?
        .into_iter()
        .next()
        .ok_or("no active browser tab found")?;
    save_page(app, &row, keyword, name)
}

fn capture(mut command: Command, input: Vec<u8>) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    let mut stdin = child.stdin.take().ok_or(UNAVAILABLE)?;
    let pipe = child.stdout.take().ok_or(UNAVAILABLE)?;
    let writer = thread::spawn(move || stdin.write_all(&input));
    let reader = thread::spawn(move || {
        let mut result = Vec::new();
        pipe.take(LIMIT as u64 + 1)
            .read_to_end(&mut result)
            .map(|_| result)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(code)) if code.success() => break,
            Ok(Some(_)) => return Err(UNAVAILABLE.into()),
            Ok(None) if start.elapsed() < Duration::from_secs(12) => {
                thread::sleep(Duration::from_millis(15))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Desktop request timed out".into());
            }
        }
    }
    writer
        .join()
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    let data = reader
        .join()
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?;
    if data.len() > LIMIT {
        return Err("Desktop snapshot too large".into());
    }
    String::from_utf8(data).map_err(|_| UNAVAILABLE.into())
}

pub fn snapshot(mode: &str, synthetic: bool) -> Result<Vec<Item>, String> {
    if !matches!(mode, "windows" | "menus" | "tabs" | "save-tab") {
        return Err("Unknown desktop view".into());
    }
    let data = if synthetic {
        demo(mode)
    } else {
        request(mode, None, "list")?
    };
    parse(mode, data)
}

fn validate_action(row: &Item, synthetic: bool, action: &str) -> Result<(), String> {
    if synthetic {
        return Err("Demo actions are disabled".into());
    }
    if !matches!(
        (row.mode.as_str(), action),
        ("windows", "focus" | "minimize" | "close")
            | ("tabs", "focus" | "close")
            | ("menus", "invoke")
    ) {
        return Err("Unknown desktop action".into());
    }
    if action == "close" && !row.can_close() {
        return Err("Close is unavailable for this item".into());
    }
    if !row.enabled() {
        return Err("The selected item is disabled".into());
    }
    Ok(())
}

pub fn activate(row: &Item, synthetic: bool, action: &str) -> Result<(), String> {
    validate_action(row, synthetic, action)?;
    let response = request(&row.mode, Some(&row.identity), action)?;
    if response["ok"] != true {
        return Err(STALE.into());
    }
    Ok(())
}

// Input is JSON on a private pipe, never interpolated into the program text.
// Re-enumerate and compare the original row before applying a native action.
const MAC: &str = r#"
ObjC.import('AppKit')
ObjC.import('CoreGraphics')
function run() {
  const q=JSON.parse(ObjC.unwrap($.NSString.alloc.initWithDataEncoding($.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile,$.NSUTF8StringEncoding)));
  const se=Application('System Events'), rows=[];
  const order=[], visible=[];
  try {
    const list=ObjC.deepUnwrap($.CGWindowListCopyWindowInfo(17,0));
    for (const info of list) {
      if (info.kCGWindowLayer!==0) continue;
      visible.push(info);
      if (order.indexOf(info.kCGWindowOwnerPID)<0) order.push(info.kCGWindowOwnerPID);
    }
  } catch (_) {}
  const apps=$.NSWorkspace.sharedWorkspace.runningApplications;
  const targets=[];
  for (let ai=0;ai<Number(apps.count);ai++) {
    const a=apps.objectAtIndex(ai);
    const pid=Number(a.processIdentifier), app=ObjC.unwrap(a.localizedName);
    if (Number(a.activationPolicy)!==0 || !pid || pid===q.pid || !app || app.toLowerCase()==='silex') continue;
    if(q.row && q.row.pid!==pid) continue;
    const rank=order.indexOf(pid);
    targets.push({pid:pid,app:app,rank:rank<0?1000000:rank,bundle:ObjC.unwrap(a.bundleIdentifier)||''});
  }
  targets.sort((a,b)=>a.rank-b.rank);
  let done=false;
  function offer(row,apply){
    if (done || rows.length>=512) return;
    if (!q.row) { rows.push(row); return; }
    if (Object.keys(row).every(k=>row[k]===q.row[k])) {
      done=true; apply();
    }
  }
  function attr(item,name,fallback) {
    try {const value=item.attributes.byName(name).value(); return value==null?fallback:value;}catch(_){return fallback;}
  }
  function pairIdentity(w,wins,info,index) {
    try {
      if (!info.bundle || w.subrole()!=='AXStandardWindow' ||
          attr(w,'AXMinimized',true)!==false || attr(w,'AXFullScreen',true)!==false) return;
      if(!info.frames) {
        info.frames=[];
        for(const candidate of wins){
          try { info.frames.push(candidate.position().concat(candidate.size()).map(Math.round)); }
          catch (_) { info.frames.push(null); }
        }
      }
      if(info.frames.some(rect=>!rect))return;
      const target=info.frames[index];
      const same = rect => rect.length===4 && rect.every((n,i)=>Math.abs(n-target[i])<=1);
      const all = visible.filter(r=>r.kCGWindowOwnerPID===info.pid);
      const rows = all.filter(r=>{
        const b=r.kCGWindowBounds;
        return same([b.X,b.Y,b.Width,b.Height].map(Math.round));
      });
      if(rows.length!==1 || info.frames.filter(same).length!==1) return;
      const wid=rows[0].kCGWindowNumber;
      const number=attr(w,'AXWindowNumber',null);
      if(number!==null && Number(number)!==wid) return;
      return {wid:wid,bundle:info.bundle,frame:target,only:wins.length===1 && all.length===1};
    } catch (_) { return; }
  }
  function shortcut(item){
    const key=attr(item,'AXMenuItemCmdChar','');
    if(!key)return '';
    const mask=Number(attr(item,'AXMenuItemCmdModifiers',0)), labels=[];
    if(mask&1)labels.push('Shift');
    if(mask&2)labels.push('Opt');
    if(mask&4)labels.push('Ctrl');
    if(!(mask&8))labels.push('Cmd');
    labels.push(String(key));
    return labels.join(' ');
  }
  function walk(menu,base,prefix,path,depth) {
    if(depth>5||done||rows.length>=512)return;
    const items=menu.menuItems();
    for(let i=0;i<items.length&&!done&&rows.length<512;i++){
      const item=items[i],label=item.name();
      if(!label || label==='—')continue;
      const enabled=!!item.enabled();
      const title=prefix+' › '+label, id=path+'.'+i, sub=item.menus();
      if(sub.length){if(enabled)walk(sub[0],base,title,id,depth+1);}
      else offer({pid:base.pid,app:base.app,id:id,title:title,enabled:enabled,checked:!!attr(item,'AXMenuItemMarkChar',''),shortcut:shortcut(item)},()=>{
        if(!enabled||!item.enabled())throw Error('Disabled');
        base.p.frontmost=true; item.click();
      });
    }
  }
  for(const info of targets) {
    if(done||rows.length>=512) break;
    const app=info.app,pid=info.pid;
    try {
      if(q.mode==='tabs'||q.mode==='save-tab'){
        const safari=['com.apple.Safari','com.apple.SafariTechnologyPreview'].indexOf(info.bundle)>=0;
        if(!safari && ['com.google.Chrome','com.google.Chrome.canary','com.brave.Browser','org.chromium.Chromium','com.microsoft.edgemac','com.vivaldi.Vivaldi','company.thebrowser.Browser'].indexOf(info.bundle)<0) continue;
        const browser=Application(info.bundle);
        if(!browser.running())continue;
        const wins=browser.windows();
        for(let wi=0;wi<wins.length&&!done&&rows.length<512;wi++){
          const win=wins[wi];
          if(q.mode==='save-tab'){
            const current=safari?win.currentTab:win.activeTab;
            return JSON.stringify([{app:app,title:safari?current.name():current.title(),url:current.url(),active:true}]);
          }
          const tabs=win.tabs(),selected=safari?win.currentTab.index():win.activeTabIndex();
          for(let ti=0;ti<tabs.length&&!done&&rows.length<512;ti++){
            const t=tabs[ti];
            const row={app:app,pid:pid,w:wi,t:ti,title:safari?t.name():t.title(),url:t.url(),active:ti+1===selected};
            offer(row,()=>{
              if(q.op==='close') { t.close(); return; }
              if(safari)win.currentTab=t;else win.activeTabIndex=ti+1;
              win.index=1;
              browser.activate();
            });
          }
        }
      } else {
        const p=se.applicationProcesses.whose({unixId:pid})[0];
        if(q.mode==='windows'){
          const wins=p.windows();
          for(let i=0;i<wins.length&&!done&&rows.length<512;i++){
            const w=wins[i];
            const entry={app:app,pid:pid,w:i,title:w.name()||app,minimized:!!attr(w,'AXMinimized',false)};
            if(!q.row && !entry.minimized) entry.pair=pairIdentity(w,wins,info,i);
            offer(entry,()=>{
              if(q.op==='close'){w.buttons.whose({subrole:'AXCloseButton'})[0].click();return;}
              w.attributes.byName('AXMinimized').value=q.op==='minimize';
              if(q.op==='focus'){ p.frontmost=true; w.actions.byName('AXRaise').perform(); }
            });
          }
        } else {
          const tops=p.menuBars[0].menuBarItems();
          for(let i=1;i<tops.length&&!done&&rows.length<512;i++){
            try {walk(tops[i].menus[0],{pid:pid,app:app,p:p},tops[i].name(),String(i),0);}
            catch (e) {if(done)throw e;}
          }
          if(rows.length) break;
        }
      }
    } catch(e) { if(done)throw e; }
  }
  return JSON.stringify(q.row?{ok:done}:rows);
}
"#;

const WINDOWS: &str = r#"
$ErrorActionPreference='Stop'
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$q=[Console]::In.ReadToEnd() | ConvertFrom-Json
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$A=[Windows.Automation.AutomationElement]
$T=[Windows.Automation.ControlType]
$S=[Windows.Automation.TreeScope]
$items=[Collections.Generic.List[object]]::new()
function FindKind($root,$kind,$scope) {
  $c=[Windows.Automation.PropertyCondition]::new($A::ControlTypeProperty,$kind)
  $root.FindAll($scope,$c)
}
function Matches($row) {
  if ($null -eq $q.row) {$items.Add($row); return $false}
  foreach ($key in $row.Keys) {
    if ($q.row.$key -cne $row[$key]) {return $false}
  }
  return $true
}
function Press($item) { $item.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }
$windows=$A::RootElement.FindAll($S::Children,[Windows.Automation.Condition]::TrueCondition)
foreach($win in $windows){
  if ($items.Count -ge 512) {break}
  $w=$win.Current
  if (!$w.Name -or !$w.NativeWindowHandle -or $w.ProcessId -eq $q.pid -or ($q.row -and $w.ProcessId -ne $q.row.pid)) {continue}
  $proc=Get-Process -Id $w.ProcessId -ErrorAction SilentlyContinue
  if (!$proc -or $proc.ProcessName -in 'silex','ShellExperienceHost','SearchHost') {continue}
  $name=$proc.ProcessName
  $row=@{app=$name;pid=$w.ProcessId;w=$w.NativeWindowHandle;title=$w.Name}
  if ($q.mode -eq 'windows') {
    if ($w.ControlType -ne $T::Window) {continue}
    try { $row.minimized=($win.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Current.WindowVisualState -eq [Windows.Automation.WindowVisualState]::Minimized) } catch { $row.minimized=$false }
    if (Matches $row){
      $p=$win.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern)
      if ($q.op -eq 'close') {$p.Close()}
      elseif ($q.op -eq 'minimize') {$p.SetWindowVisualState([Windows.Automation.WindowVisualState]::Minimized)}
      else {
        if ($p.Current.WindowVisualState -eq [Windows.Automation.WindowVisualState]::Minimized){$p.SetWindowVisualState([Windows.Automation.WindowVisualState]::Normal)}
        $win.SetFocus()
      }
      '{"ok":true}';exit
    }
    continue
  }
  if($q.mode -eq 'menus'){
    $i=0
    foreach ($bar in (FindKind $win $T::MenuBar $S::Descendants)){
      foreach($m in (FindKind $bar $T::MenuItem $S::Descendants)){
        if($items.Count -ge 512){break}
        $i++
        if(!$m.Current.Name -or !$m.GetCurrentPropertyValue($A::IsInvokePatternAvailableProperty)){continue}
        $entry=$row.Clone();$entry.id=$i;$entry.title=$m.Current.Name
        $entry.enabled=$m.Current.IsEnabled
        $entry.shortcut=$m.Current.AcceleratorKey
        if(Matches $entry){if(!$m.Current.IsEnabled){throw 'Disabled'};Press $m;'{"ok":true}';exit}
      }
    }
    if($items.Count){break}
    continue
  }
  if($name -notin 'chrome','msedge','brave','vivaldi','firefox','opera','arc','chromium'){continue}
  $url=''
  foreach ($field in (FindKind $win $T::Edit $S::Descendants)) {
    if($field.Current.AutomationId -notin 'urlbar-input','addressEditBox','omnibox' -and $field.Current.Name -notin 'Address and search bar','Address bar','Search with Google or enter address','アドレス検索バー','アドレス バーと検索バー'){continue}
    $val=$field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
    if($val -match '^https?://'){$url=$val}
    break
  }
  if($q.mode -eq 'save-tab'){
    if($url){$row.url=$url;$row.active=$true;$items.Add($row)}
    break
  }
  $i=0
  foreach ($tab in (FindKind $win $T::TabItem $S::Descendants)){
    if ($items.Count -ge 512){break}
    $i++
    if(!$tab.Current.Name -or !$tab.GetCurrentPropertyValue($A::IsSelectionItemPatternAvailableProperty)){continue}
    $select=$tab.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern)
    $entry=$row.Clone();$entry.id=$i;$entry.title=$tab.Current.Name;$entry.active=$select.Current.IsSelected
    if($entry.active){$entry.url=$url}
    $closeButton=$null
    try {
      foreach($b in (FindKind $tab $T::Button $S::Descendants)){
        if($b.Current.IsEnabled -and $b.Current.Name -in 'Close','Close tab','タブを閉じる' -and $b.GetCurrentPropertyValue($A::IsInvokePatternAvailableProperty)){
          $closeButton=$b
          break
        }
      }
    } catch { $closeButton=$null }
    $entry.can_close=($null -ne $closeButton)
    if(Matches $entry){
      if($q.op -eq 'close'){
        if(!$entry.can_close){throw 'Close unavailable'}
        Press $closeButton
        '{"ok":true}';exit
      }
      $select.Select()
      $win.SetFocus()
      '{"ok":true}';exit
    }
  }
}
if ($q.row) {'{"ok":false}'} else {ConvertTo-Json -InputObject $items.ToArray() -Compress -Depth 4}
"#;
fn request(mode: &str, row: Option<&Value>, op: &str) -> Result<Value, String> {
    let opts = serde_json::to_vec(&json!({"mode":mode,"pid":std::process::id(),"row":row,"op":op}))
        .map_err(|_| UNAVAILABLE)?;
    let mut cmd = match std::env::consts::OS {
        "macos" => Command::new("/usr/bin/osascript"),
        "windows" => Command::new("powershell.exe"),
        "linux" if mode == "save-tab" => return Ok(json!([])),
        "linux" if mode == "windows" => return linux_windows(row, op),
        _ => return Err("Browser tabs and application menus require macOS or Windows.".into()),
    };
    if cfg!(target_os = "macos") {
        cmd.args(["-l", "JavaScript", "-e", MAC]);
    } else {
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", WINDOWS]);
    }
    let data = capture(cmd, opts)?;
    serde_json::from_str(data.trim()).map_err(|_| UNAVAILABLE.into())
}

fn x11_list(data: &str) -> Vec<Value> {
    data.lines()
        .filter_map(|line| {
            // wmctrl -l -p -x lists id, desktop, pid, WM_CLASS, machine, title.
            let mut cols = line.split_whitespace();
            let id = cols.next()?.strip_prefix("0x")?;
            let id = u32::from_str_radix(id, 16).ok().filter(|id| *id > 0)?;
            cols.next()?;
            let pid = cols.next()?.parse::<u32>().ok()?;
            let app = cols.next()?.rsplit('.').next()?;
            cols.next()?;
            let title = cols.collect::<Vec<_>>().join(" ");
            if pid == std::process::id() || title.is_empty() {
                return None;
            }
            Some(json!({"app":app,"pid":pid,"id":id,"title":title}))
        })
        .take(MAX_ITEMS)
        .collect()
}

fn linux_windows(row: Option<&Value>, op: &str) -> Result<Value, String> {
    let mut command = Command::new("wmctrl");
    command.args(["-l", "-p", "-x"]);
    let items = x11_list(&capture(command, vec![])?);
    let Some(target) = row else {
        return Ok(Value::Array(items));
    };
    if !items.contains(target) {
        return Err(STALE.into());
    }
    let id = target["id"].as_u64().ok_or(STALE)?.to_string();
    let mut cmd = Command::new(if op == "minimize" {
        "xdotool"
    } else {
        "wmctrl"
    });
    cmd.args([
        match op {
            "minimize" => "windowminimize",
            "focus" => "-ia",
            "close" => "-ic",
            _ => return Err(STALE.into()),
        },
        &id,
    ]);
    capture(cmd, vec![])?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_order_and_actions() {
        let rows = snapshot("tabs", true).unwrap();
        assert_eq!(rank(&rows, ""), (0..6).collect::<Vec<_>>());
        assert_eq!(rank(&rows, "ownership"), vec![1, 5]);
        assert_eq!(rank(&rows, "safari ownership"), vec![5]);
        assert_eq!(rank(&rows, "brave GitHub"), vec![0]);
        assert!(rank(&rows, "rust Brave").is_empty());
        assert!(activate(&rows[0], true, "close").is_err());
        for mode in ["windows", "menus", "save-tab"] {
            assert!(!snapshot(mode, true).unwrap().is_empty());
        }
        let windows = snapshot("windows", true).unwrap();
        assert_eq!(windows.len(), 5);
        assert!(windows[4].minimized());
        assert!(windows[0].active);
        assert_eq!(rank(&windows, "terminal").len(), 2);
        let menus = snapshot("menus", true).unwrap();
        assert_eq!(menus.len(), 10);
        assert!(menus[8].checked());
        assert!(menus[3].shortcut().unwrap().starts_with("Shift "));
        assert!(!menus[5].enabled());
        assert_eq!(
            validate_action(&menus[5], false, "invoke").unwrap_err(),
            "The selected item is disabled"
        );
        assert_eq!(rank(&menus, "Export").len(), 2);
        assert!(validate_action(&menus[0], false, "invoke").is_ok());
        assert!(validate_action(&menus[0], false, "close").is_err());
        assert!(validate_action(&windows[0], false, "invoke").is_err());
        let invalid=parse("menus",json!([{"title":"Example","app":"Test","shortcut":"Ctrl\nKey"},{"title":"Overflow","app":"Test","shortcut":"Z".repeat(49)}])).unwrap();
        assert!(invalid.iter().all(|row| row.shortcut().is_none()));
        let mut app = Launcher::new(Default::default(), true);
        let data = active_tab(&app).unwrap();
        assert_eq!(data["browser"], "Brave Browser");
        assert_eq!(data["url"], "https://github.com/anomalyco/switchblade");
        assert!(save_tab(&mut app, "", "").is_err());
    }
    #[test]
    fn keyword_and_domain_rules() {
        let url = "https://github.com/anomalyco/switchblade";
        let title = "anomalyco/switchblade: Fast launcher - Brave";
        let (kw, name) = suggested(url, title, &[]).unwrap();
        assert_eq!(
            (&*kw, &*name),
            ("switchblade", "anomalyco/switchblade: Fast launcher")
        );
        assert_eq!(
            suggested(url, "Switchblade — Safari", &[(kw, name, url.into())])
                .unwrap()
                .0,
            "switchblade2"
        );
        assert_eq!(
            suggested(
                "https://docs.blood-lang.org/guide",
                "Guide - Google Chrome",
                &[]
            )
            .unwrap(),
            ("bloodlang".into(), "Guide".into())
        );
        let title = "検索".repeat(14);
        let (_, truncated) = suggested(url, &title, &[]).unwrap();
        assert!(truncated.ends_with('…') && truncated.len() <= 50);
        for raw in [
            "mailto:test@example.invalid",
            "javascript:void(0)",
            "https://user@example.invalid",
            "https://example.invalid/\n",
            "https://example.invalid/{query}",
        ] {
            assert!(suggested(raw, title.as_str(), &[]).is_err());
        }
    }
    #[test]
    fn tab_close_capability_is_independent_of_address_visibility() {
        for url in ["", "https://example.org/"] {
            for allowed in [true, false] {
                let row = parse(
                    "tabs",
                    json!([{"title":"Sample","url":url,"app":"Test","can_close":allowed}]),
                )
                .unwrap()
                .pop()
                .unwrap();
                assert_eq!(row.can_close(), allowed);
                assert_eq!(validate_action(&row, false, "close").is_ok(), allowed);
                assert!(validate_action(&row, false, "focus").is_ok());
                assert_eq!(row.url, url);
            }
        }
    }

    #[test]
    fn native_row_limits_and_parser() {
        assert!(parse("tabs", json!({})).is_err());
        assert!(parse("tabs", Value::Array(vec![json!({}); 513])).is_err());
        let sample = json!([{"title":"About","url":"about:blank","app":"Test"}]);
        assert_eq!(parse("tabs", sample.clone()).unwrap()[0].url, "");
        assert!(parse("save-tab", sample).unwrap().is_empty());
        let rows =
            x11_list("0x0012 2 0 app.Sample host A window title\n0xZZ 2 0 bad host Broken\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], 18);
        assert_eq!(rows[0]["title"], "A window title");
    }
}
