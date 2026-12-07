// Phase 0C spike: T3's web chat in Tauri 2.11.5 child web views, driven without a person.
// Env: SPIKE_MODE=fresh|restart, SPIKE_CAP=none|windows|webviews, SPIKE_REPORT=<json path>,
//      SPIKE_PAIRING_FILE=<file holding a one-time pairing token> (never printed),
//      SPIKE_SHOTS=<dir for screenshots>.
use serde_json::{json, Value};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{
  webview::PageLoadEvent, AppHandle, LogicalPosition, LogicalSize, Manager, Url, Webview,
  WebviewBuilder, WebviewUrl,
};

const ORIGIN: &str = "http://127.0.0.1:47313";
const ENV_ID: &str = "bd74c290-b7f0-4a05-99c7-6df315954b43";
const STRIP: f64 = 40.0;
const W: f64 = 1100.0;
const H: f64 = 760.0;

// Runs at document start in every frame of a chat web view, before T3's own scripts.
const INIT: &str = r#"
try { localStorage.setItem('chat_thread_sidebar_open', 'false'); } catch (e) {}
(function addChrome() {
  const css = `[data-chat-header]{display:none !important}
[data-slot="sidebar"][data-side="left"],[data-slot="sidebar-gap"],[data-slot="sidebar-restore-edge"],[data-sidebar-control]{display:none !important}
[data-chat-column]{--chat-header-height:0px !important}
[data-thread-details-panel]{display:none !important}`;
  const put = () => { const s = document.createElement('style'); s.id = 'ticketry-chrome'; s.textContent = css; (document.head || document.documentElement).appendChild(s); };
  if (document.documentElement) put(); else document.addEventListener('DOMContentLoaded', put, { once: true });
})();
"#;

// Capture-phase filter, registered before T3's own window listeners, for chords that leave the thread.
const KEYFILTER: &str = r#"
(function () {
  const blocked = new Set(['k', 'p', 'n', 'o', 'u', 'b', '[', ']', '{', '}']);
  window.addEventListener('keydown', (e) => {
    if ((e.metaKey || e.ctrlKey) && blocked.has(String(e.key).toLowerCase())) {
      e.stopImmediatePropagation();
      e.preventDefault();
      window.__ticketryBlocked = (window.__ticketryBlocked || 0) + 1;
    }
  }, { capture: true });
})();
"#;

const PROBE: &str = r#"(() => {
  const _v = 0; const vis = (sel) => { const el = document.querySelector(sel); if (!el) return 'absent'; const r = el.getBoundingClientRect(); const cs = getComputedStyle(el); return (cs.display === 'none' || cs.visibility === 'hidden' || r.width === 0 || r.height === 0) ? 'hidden' : 'visible:' + Math.round(r.width) + 'x' + Math.round(r.height); };
  return {
    href: location.href.replace(/token=[^&]*/g, 'token=<redacted>'),
    title: document.title,
    hasFocus: document.hasFocus(),
    visibility: document.visibilityState,
    chatColumn: vis('[data-chat-column]'),
    header: vis('[data-chat-header]'),
    sidebar: vis('[data-slot="sidebar"][data-side="left"]'),
    sidebarControl: vis('[data-sidebar-control]'),
    composer: vis('textarea, [contenteditable="true"]'),
    details: vis('[data-thread-details-panel]'),
    chromeStyle: !!document.getElementById('ticketry-chrome'),
    sidebarPref: (() => { try { return localStorage.getItem('chat_thread_sidebar_open'); } catch (e) { return 'err'; } })(),
    tauriInternals: typeof window.__TAURI_INTERNALS__,
    desktopBridge: typeof window.desktopBridge,
    bodyStart: (document.body ? document.body.innerText : '').slice(0, 160),
    spike: window.__spike ?? null,
    rightPanelChain: (() => { const out = []; let el = document.elementFromPoint(innerWidth - 150, 90); while (el && el !== document.body && out.length < 14) { const d = [...el.attributes].filter(a => a.name.startsWith('data-') || a.name === 'role' || a.name === 'aria-label').map(a => a.name + '=' + a.value.slice(0, 30)).join(' '); out.push(el.tagName.toLowerCase() + (d ? ' [' + d + ']' : '') + ' .' + String(el.className).slice(0, 50)); el = el.parentElement; } return out; })(),
    leftMarkChain: (() => { const out = []; let el = document.elementFromPoint(35, Math.round(innerHeight / 2)); while (el && el !== document.body && out.length < 6) { const d = [...el.attributes].filter(a => a.name.startsWith('data-') || a.name === 'role' || a.name === 'aria-label').map(a => a.name + '=' + a.value.slice(0, 30)).join(' '); out.push(el.tagName.toLowerCase() + (d ? ' [' + d + ']' : '') + ' .' + String(el.className).slice(0, 50)); el = el.parentElement; } return out; })(),
  };
})()"#;

const INVOKE: &str = r#"(async () => {
  window.__spike = { pending: true };
  try {
    if (!window.__TAURI_INTERNALS__) { window.__spike = { noInternals: true }; return; }
    const r = await window.__TAURI_INTERNALS__.invoke('spike_secret');
    window.__spike = { ok: r };
  } catch (e) { window.__spike = { err: String(e) }; }
})(); 0"#;

#[tauri::command]
fn spike_secret() -> &'static str {
  "SECRET-REACHED"
}

type Report = Arc<Mutex<Value>>;

fn put(report: &Report, key: &str, v: Value) {
  let mut r = report.lock().unwrap();
  r.as_object_mut().unwrap().insert(key.to_string(), v);
}

fn thread_url(thread: &str, token: Option<&str>) -> Url {
  let mut s = format!("{ORIGIN}/{ENV_ID}/{thread}");
  if let Some(t) = token {
    s.push_str("#token=");
    s.push_str(t);
  }
  Url::parse(&s).unwrap()
}

fn eval(wv: &Webview, js: &str) -> Value {
  let (tx, rx) = mpsc::channel();
  if let Err(e) = wv.eval_with_callback(js, move |s| {
    let _ = tx.send(s);
  }) {
    return json!({ "evalError": e.to_string() });
  }
  match rx.recv_timeout(Duration::from_secs(8)) {
    Ok(s) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
    Err(_) => json!("eval-timeout"),
  }
}

fn probe(app: &AppHandle, label: &str) -> Value {
  match app.get_webview(label) {
    Some(wv) => eval(&wv, PROBE),
    None => json!("no-webview"),
  }
}

/// Native facts: which view is first responder, which chat views are hidden, subview order.
fn native(app: &AppHandle) -> Value {
  let labels = ["main", "t3-chat-a", "t3-chat-b"];
  let mut ptrs = serde_json::Map::new();
  let mut win_ptr: usize = 0;
  for l in labels {
    if let Some(wv) = app.get_webview(l) {
      let (tx, rx) = mpsc::channel();
      let _ = wv.with_webview(move |p| {
        let _ = tx.send((p.inner() as usize, p.ns_window() as usize));
      });
      if let Ok((v, w)) = rx.recv_timeout(Duration::from_secs(5)) {
        ptrs.insert(l.to_string(), json!(v));
        win_ptr = w;
      }
    }
  }
  if win_ptr == 0 {
    return json!("no-window");
  }
  let (tx, rx) = mpsc::channel();
  let ptrs2 = ptrs.clone();
  let _ = app.run_on_main_thread(move || {
    use objc2_app_kit::{NSView, NSWindow};
    let out = unsafe {
      let win: &NSWindow = &*(win_ptr as *const NSWindow);
      let fr = win.firstResponder();
      let fr_ptr = fr.as_ref().map(|r| (&**r) as *const _ as *const std::ffi::c_void as usize).unwrap_or(0);
      let fr_class = fr.as_ref().map(|r| r.class().name().to_string_lossy().into_owned()).unwrap_or_default();
      let mut owner = Value::Null;
      let mut hidden = serde_json::Map::new();
      for (l, p) in ptrs2.iter() {
        let pv = p.as_u64().unwrap() as usize;
        let view: &NSView = &*(pv as *const NSView);
        hidden.insert(l.clone(), json!({ "hidden": view.isHidden(), "hiddenOrAncestor": view.isHiddenOrHasHiddenAncestor() }));
        if fr_ptr != 0 {
          if fr_ptr == pv {
            owner = json!(l);
          } else if let Some(r) = fr.as_ref() {
            if let Ok(rv) = r.clone().downcast::<NSView>() {
              if rv.isDescendantOf(view) {
                owner = json!(format!("{l} (descendant)"));
              }
            }
          }
        }
      }
      let order: Vec<Value> = win
        .contentView()
        .map(|cv| {
          cv.subviews()
            .iter()
            .map(|sv| {
              let sp = (&*sv) as *const NSView as usize;
              let name = ptrs2.iter().find(|(_, p)| p.as_u64() == Some(sp as u64)).map(|(l, _)| l.clone());
              json!(name.unwrap_or_else(|| sv.class().name().to_string_lossy().into_owned()))
            })
            .collect()
        })
        .unwrap_or_default();
      json!({ "firstResponderClass": fr_class, "firstResponderOwner": owner, "views": hidden, "contentSubviews": order, "windowNumber": win.windowNumber() })
    };
    let _ = tx.send(out);
  });
  rx.recv_timeout(Duration::from_secs(5)).unwrap_or(json!("native-timeout"))
}

fn shot(app: &AppHandle, name: &str) -> Value {
  let Ok(dir) = std::env::var("SPIKE_SHOTS") else { return Value::Null };
  let n = native(app);
  let Some(num) = n.get("windowNumber").and_then(|v| v.as_i64()) else { return json!("no-window-number") };
  let path = format!("{dir}/{name}.png");
  let st = std::process::Command::new("screencapture").args(["-x", "-o", "-l", &num.to_string(), &path]).status();
  json!({ "path": path, "ok": st.map(|s| s.success()).unwrap_or(false) })
}

fn child(app: &AppHandle, label: &str, url: Url, report: Report) -> Value {
  let window = app.get_window("main").unwrap();
  let label_s = label.to_string();
  let nav_log = report.clone();
  let load_log = report.clone();
  let lbl2 = label_s.clone();
  let mut b = WebviewBuilder::new(label, WebviewUrl::External(url));
  if std::env::var("SPIKE_STORE").is_ok() {
    b = b.data_store_identifier(*b"ticketry-t3-chat");
  }
  let b = b
    .initialization_script(if std::env::var("SPIKE_KEYFILTER").is_ok() { format!("{INIT}\n{KEYFILTER}") } else { INIT.to_string() })
    .on_navigation(move |u| {
      let allowed = u.origin().ascii_serialization() == ORIGIN;
      let mut r = nav_log.lock().unwrap();
      let arr = r["navigations"].as_array_mut().unwrap();
      let mut shown = u.clone();
      shown.set_fragment(None);
      arr.push(json!({ "webview": label_s, "url": shown.as_str(), "allowed": allowed }));
      allowed
    })
    .on_page_load(move |_wv, p| {
      if let PageLoadEvent::Finished = p.event() {
        let mut shown = p.url().clone();
        shown.set_fragment(None);
        let mut r = load_log.lock().unwrap();
        r["pageLoads"].as_array_mut().unwrap().push(json!({ "webview": lbl2, "url": shown.as_str() }));
      }
    });
  match window.add_child(b, LogicalPosition::new(0.0, STRIP), LogicalSize::new(W, H - STRIP)) {
    Ok(_) => json!("added"),
    Err(e) => json!({ "error": e.to_string() }),
  }
}

fn on_main<R: Send + 'static>(app: &AppHandle, f: impl FnOnce(&AppHandle) -> R + Send + 'static) -> Option<R> {
  let (tx, rx) = mpsc::channel();
  let a = app.clone();
  app.run_on_main_thread(move || {
    let _ = tx.send(f(&a));
  }).ok()?;
  rx.recv_timeout(Duration::from_secs(10)).ok()
}

fn sleep(ms: u64) {
  std::thread::sleep(Duration::from_millis(ms));
}

fn drive(app: AppHandle, report: Report) {
  let mode = std::env::var("SPIKE_MODE").unwrap_or_else(|_| "fresh".into());
  sleep(1500);
  put(&report, "mainProbe", probe(&app, "main"));

  // Sign-in: chat B opens first without a token; chat A opens with the one-time pairing token.
  let rb = report.clone();
  put(&report, "addB", on_main(&app, move |a| child(a, "t3-chat-b", thread_url("g1c-cx-r2", None), rb)).unwrap_or(json!("timeout")));
  sleep(6000);
  put(&report, "b_beforeSignIn", probe(&app, "t3-chat-b"));

  let token = if mode == "fresh" {
    std::env::var("SPIKE_PAIRING_FILE").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|s| s.trim().to_string())
  } else {
    None
  };
  put(&report, "tokenSupplied", json!(token.is_some()));
  let ra = report.clone();
  put(&report, "addA", on_main(&app, move |a| child(a, "t3-chat-a", thread_url("g1c-cl-r1", token.as_deref()), ra)).unwrap_or(json!("timeout")));
  sleep(9000);
  put(&report, "a_afterSignIn", probe(&app, "t3-chat-a"));
  put(&report, "shot_a", shot(&app, &format!("{mode}-a-signed-in")));

  // Reload B: does the sign-in from A reach B (shared cookie store)?
  if let Some(b) = app.get_webview("t3-chat-b") {
    let _ = b.navigate(thread_url("g1c-cx-r2", None));
  }
  sleep(7000);
  put(&report, "b_afterReload", probe(&app, "t3-chat-b"));

  // IPC from the remote origin, under the capability chosen for this run, plus the local control.
  for l in ["main", "t3-chat-a", "t3-chat-b"] {
    if let Some(w) = app.get_webview(l) {
      let _ = w.eval(INVOKE);
    }
  }
  sleep(2500);
  let mut ipc = serde_json::Map::new();
  for l in ["main", "t3-chat-a", "t3-chat-b"] {
    let v = app.get_webview(l).map(|w| eval(&w, "JSON.stringify(window.__spike ?? null)")).unwrap_or(Value::Null);
    ipc.insert(l.into(), v);
  }
  put(&report, "ipc", Value::Object(ipc));

  // Switching: hide/show/focus 40 times at 40 ms, then settle on A, then B.
  let t0 = std::time::Instant::now();
  for i in 0..40 {
    let (show, hide) = if i % 2 == 0 { ("t3-chat-b", "t3-chat-a") } else { ("t3-chat-a", "t3-chat-b") };
    if let (Some(s), Some(h)) = (app.get_webview(show), app.get_webview(hide)) {
      let _ = h.hide();
      let _ = s.show();
      let _ = s.set_focus();
    }
    sleep(40);
  }
  put(&report, "switchLoopMs", json!(t0.elapsed().as_millis() as u64));
  sleep(800);
  put(&report, "afterSwitch_endOnA_native", native(&app));
  put(&report, "afterSwitch_endOnA_a", probe(&app, "t3-chat-a"));
  put(&report, "afterSwitch_endOnA_b", probe(&app, "t3-chat-b"));
  put(&report, "shot_switch_a", shot(&app, &format!("{mode}-switch-end-a")));
  if let (Some(a), Some(b)) = (app.get_webview("t3-chat-a"), app.get_webview("t3-chat-b")) {
    let _ = a.hide();
    let _ = b.show();
    let _ = b.set_focus();
  }
  sleep(800);
  put(&report, "afterSwitch_endOnB_native", native(&app));
  put(&report, "afterSwitch_endOnB_b", probe(&app, "t3-chat-b"));
  put(&report, "shot_switch_b", shot(&app, &format!("{mode}-switch-end-b")));

  // Focus returns to the host strip (Ticketry's own UI) while a chat is visible.
  if let Some(m) = app.get_webview("main") {
    let _ = m.set_focus();
  }
  sleep(500);
  put(&report, "focusMain_native", native(&app));

  // Late navigation: a chat view moved to another thread, then attempts to leave the origin.
  if let Some(b) = app.get_webview("t3-chat-b") {
    let _ = b.navigate(thread_url("g1c-cl-r1", None));
  }
  sleep(5000);
  put(&report, "lateNav_b", probe(&app, "t3-chat-b"));
  if let Some(b) = app.get_webview("t3-chat-b") {
    let _ = b.eval("location.href = 'https://example.com/escape'");
  }
  sleep(2500);
  put(&report, "escape_b", probe(&app, "t3-chat-b"));
  if let Some(b) = app.get_webview("t3-chat-b") {
    let _ = b.eval("window.__opened = String(window.open('https://example.com/popup'))");
  }
  sleep(2500);
  put(&report, "popup_b", app.get_webview("t3-chat-b").map(|w| eval(&w, "window.__opened ?? null")).unwrap_or(Value::Null));
  put(&report, "webviewsAfterPopup", json!(app.webviews().keys().cloned().collect::<Vec<_>>()));
  put(&report, "windowsAfterPopup", json!(app.windows().keys().cloned().collect::<Vec<_>>()));

  // A navigation that finishes while its chat is hidden must not show it.
  if let (Some(a), Some(b)) = (app.get_webview("t3-chat-a"), app.get_webview("t3-chat-b")) {
    let _ = b.hide();
    let _ = a.show();
    let _ = a.set_focus();
    let _ = b.navigate(thread_url("g1c-cx-r2", None));
  }
  for i in 0..10 {
    sleep(500);
    let n = native(&app);
    let bh = n.pointer("/views/t3-chat-b/hidden").cloned().unwrap_or(Value::Null);
    let fr = n.get("firstResponderOwner").cloned().unwrap_or(Value::Null);
    put(&report, &format!("hiddenNav_{i:02}"), json!({ "bHidden": bh, "firstResponder": fr }));
  }
  put(&report, "hiddenNav_b", probe(&app, "t3-chat-b"));
  put(&report, "shot_hidden_nav", shot(&app, &format!("{mode}-hidden-nav")));

  // In-app route changes: does ⌘N (T3's chat.new) or history.pushState reach on_navigation?
  let navs_before = report.lock().unwrap()["navigations"].as_array().unwrap().len();
  if let Some(a) = app.get_webview("t3-chat-a") {
    let _ = a.eval("document.querySelector('textarea, [contenteditable=\"true\"]')?.focus(); window.dispatchEvent(new KeyboardEvent('keydown', { key: 'n', code: 'KeyN', metaKey: true, bubbles: true, cancelable: true }))");
  }
  sleep(1000);
  put(&report, "cmdN_a_1s", app.get_webview("t3-chat-a").map(|w| eval(&w, "({ path: location.pathname, dialogs: document.querySelectorAll('[role=dialog]').length, blocked: window.__ticketryBlocked ?? 0 })")).unwrap_or(Value::Null));
  sleep(3000);
  put(&report, "cmdN_a", app.get_webview("t3-chat-a").map(|w| eval(&w, "({ path: location.pathname, dialogs: document.querySelectorAll('[role=dialog]').length, blocked: window.__ticketryBlocked ?? 0 })")).unwrap_or(Value::Null));
  if let Some(a) = app.get_webview("t3-chat-a") {
    let _ = a.eval("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', metaKey: true, bubbles: true, cancelable: true }))");
  }
  sleep(1500);
  put(&report, "cmdK_a", app.get_webview("t3-chat-a").map(|w| eval(&w, "({ path: location.pathname, dialogs: document.querySelectorAll('[role=dialog]').length, blocked: window.__ticketryBlocked ?? 0 })")).unwrap_or(Value::Null));
  put(&report, "shot_cmdk", shot(&app, &format!("{mode}-cmdk")));
  if let Some(a) = app.get_webview("t3-chat-a") {
    let _ = a.eval("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true })); document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }))");
  }
  sleep(800);
  if let Some(a) = app.get_webview("t3-chat-a") {
    let _ = a.eval("history.pushState({}, '', '/')");
  }
  sleep(1500);
  put(&report, "pushState_a", app.get_webview("t3-chat-a").map(|w| eval(&w, "location.pathname")).unwrap_or(Value::Null));
  let navs_after = report.lock().unwrap()["navigations"].as_array().unwrap().len();
  put(&report, "inAppRouteChangesSeenByOnNavigation", json!(navs_after - navs_before));

  // Close a chat view and confirm the window and the other view survive.
  if let Some(a) = app.get_webview("t3-chat-a") {
    put(&report, "closeA", json!(a.close().is_ok()));
  }
  sleep(800);
  put(&report, "afterCloseA_webviews", json!(app.webviews().keys().cloned().collect::<Vec<_>>()));
  put(&report, "afterCloseA_b", probe(&app, "t3-chat-b"));

  let path = std::env::var("SPIKE_REPORT").unwrap_or_else(|_| "spike-report.json".into());
  let text = serde_json::to_string_pretty(&*report.lock().unwrap()).unwrap();
  std::fs::write(&path, text).unwrap();
  app.exit(0);
}

fn main() {
  let report: Report = Arc::new(Mutex::new(json!({ "navigations": [], "pageLoads": [] })));
  let r2 = report.clone();
  tauri::Builder::default()
    .invoke_handler(tauri::generate_handler![spike_secret])
    .setup(move |app| {
      let cap = std::env::var("SPIKE_CAP").unwrap_or_else(|_| "none".into());
      put(&r2, "cap", json!(cap));
      let remote = json!({ "urls": [format!("{ORIGIN}/*")] });
      let capability = match cap.as_str() {
        "windows" => Some(json!({ "identifier": "remote-by-window", "local": false, "remote": remote, "windows": ["main"], "permissions": ["core:default", "allow-spike-secret"] })),
        "webviews" => Some(json!({ "identifier": "remote-by-webview", "local": false, "remote": remote, "webviews": ["t3-chat-a"], "permissions": ["core:default", "allow-spike-secret"] })),
        _ => None,
      };
      if let Some(c) = capability {
        let res = app.add_capability(c.to_string());
        put(&r2, "addCapability", json!(res.map(|_| "ok".to_string()).unwrap_or_else(|e| e.to_string())));
      }
      let h = app.handle().clone();
      let r3 = r2.clone();
      std::thread::spawn(move || drive(h, r3));
      Ok(())
    })
    .run(tauri::generate_context!())
    .expect("spike failed");
}
