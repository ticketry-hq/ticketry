//! Disposable desktop proof only. The harness has one preconfigured run.
//! Only the trusted main view participates in media negotiation.
use super::{chat_frame, open_chat, wait_live, DrivenChat, Selections};
use crate::agent_chat::{control, route_guard, state::AgentChatState, views::ChatTabState};
use crate::desktop::main_webview::MAIN_WEBVIEW_LABEL;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, Runtime, Webview};
use ticketry_chat_host::{route_verdict, RouteVerdict};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    sync::oneshot,
    time::{sleep, timeout},
};

const RUN: &str = "voice-proof";

pub(super) async fn drive<R: Runtime>(app: &AppHandle<R>, socket: PathBuf) -> Value {
    let state = app.state::<AgentChatState>();
    if state.uses_supervised_host() || std::env::var_os("TICKETRY_AGENT_CHAT_DEV").is_none() {
        return json!({"failed":"voice proof requires a disposable development endpoint"});
    }
    let Some(frame) = chat_frame(app) else {
        return json!({"failed":"no chat frame"});
    };
    let mut selections = Selections::default();
    let Ok(chat) = open_chat(app, RUN, frame, &mut selections).await else {
        return json!({"failed":"could not select the proof run"});
    };
    let Some(main) = app.get_webview(MAIN_WEBVIEW_LABEL) else {
        return json!({"failed":"no main view"});
    };
    let outcome = if wait_live(app, RUN).await && composer_ready(&chat.webview).await {
        timeout(
            Duration::from_secs(480),
            serve(app, &main, &chat, selections.0, socket),
        )
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| {
            let views = state.views();
            json!({"failed":"voice proof ended unexpectedly","overlay":views.overlay_open,
                "current":views.is_current(chat.webview.label(), selections.0),
                "state":views.selected_view().map(|v| v.state.as_str())})
        })
    } else {
        json!({"failed":"chat never became live"})
    };
    let _ = main.eval("window.__voiceProof?.stop()");
    control::close(app, RUN);
    outcome
}

// The document-start route lock can be live before T3 finishes pairing.
// A chat is selectable for the proof only after its editor is mounted.
async fn composer_ready<R: Runtime>(view: &Webview<R>) -> bool {
    timeout(Duration::from_secs(25), async {
        loop {
            let (tx, rx) = oneshot::channel();
            let tx = Mutex::new(Some(tx));
            if view.eval_with_callback(
                r#"!!document.querySelector('[contenteditable="true"]')?.getClientRects().length"#,
                move |value| {
                    if let Some(tx) = tx.lock().ok().and_then(|mut tx| tx.take()) {
                        let _ = tx.send(value);
                    }
                }
            ).is_err() { return false; }
            if matches!(rx.await.as_deref(), Ok("true")) {
                return true;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .unwrap_or(false)
}

async fn selection<R: Runtime>(
    app: &AppHandle<R>,
    chat: &DrivenChat<R>,
    generation: u64,
) -> Option<Value> {
    let state = app.state::<AgentChatState>();
    let endpoint = state.endpoint()?;
    let public = endpoint.public_view();
    let thread = public.threads.get(RUN)?;
    let label = chat.webview.label();
    let report = route_guard::sample(&chat.webview).await?;
    if !endpoint.is_on_origin(chat.webview.url().ok()?.as_str())
        || endpoint.thread_path(thread) != chat.thread_path
        || route_verdict(Some(&report), &chat.thread_path) != RouteVerdict::Live
    {
        return None;
    }
    let views = state.views();
    let view = views.selected_view()?;
    if views.overlay_open
        || !views.is_current(label, generation)
        || !view.shown
        || view.state != ChatTabState::Live
        || view.thread_id != *thread
        || view.run_id != RUN
    {
        return None;
    }
    Some(
        json!({"endpoint":public.origin,"environmentId":public.environment_id,"threadId":thread,
        "viewLabel":label,"generation":generation,"runId":RUN,"edition":ticketry_edition::EDITION.name()}),
    )
}

async fn serve<R: Runtime>(
    app: &AppHandle<R>,
    main: &Webview<R>,
    chat: &DrivenChat<R>,
    generation: u64,
    socket: PathBuf,
) -> Option<Value> {
    let mut stream = BufReader::new(UnixStream::connect(socket).await.ok()?);
    main.eval(include_str!("voice_media.js")).ok()?;
    let bound = selection(app, chat, generation).await?;
    let mut lines = (&mut stream).lines();
    loop {
        let line = tokio::select! {
            read = lines.next_line() => read.ok()??,
            _ = sleep(Duration::from_millis(200)) => {
                if selection(app, chat, generation).await.as_ref() != Some(&bound) { return None; }
                continue;
            }
        };
        let request: Value = serde_json::from_str(&line).ok()?;
        let op = request["op"].as_str()?;
        if op == "stop" {
            let stopped = media(main, &request).await?;
            lines
                .get_mut()
                .get_mut()
                .write_all(format!("{stopped}\n").as_bytes())
                .await
                .ok()?;
            return Some(json!({"released":stopped["released"]}));
        }
        if selection(app, chat, generation).await.as_ref() != Some(&bound) {
            return None;
        }
        let answer = match op {
            "selection" => bound.clone(),
            "offer" | "answer" | "speak" | "stats" => media(main, &request).await?,
            _ => return None,
        };
        lines
            .get_mut()
            .get_mut()
            .write_all(format!("{answer}\n").as_bytes())
            .await
            .ok()?;
    }
}

// WKWebView eval returns immediately for a Promise. Read only its settled result.
async fn media<R: Runtime>(main: &Webview<R>, request: &Value) -> Option<Value> {
    main.eval(format!("window.__voiceProof.run({request})"))
        .ok()?;
    timeout(Duration::from_secs(15), async {
        loop {
            let (tx, rx) = oneshot::channel();
            let tx = Mutex::new(Some(tx));
            main.eval_with_callback("window.__voiceProof.result", move |value| {
                if let Some(tx) = tx.lock().ok().and_then(|mut tx| tx.take()) {
                    let _ = tx.send(value);
                }
            })
            .ok()?;
            let result: Value = serde_json::from_str(&rx.await.ok()?).ok()?;
            if !result.is_null() {
                return Some(result);
            }
            sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .ok()
    .flatten()
}
