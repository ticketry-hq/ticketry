//! The page's whole vocabulary. `build.rs` and `capabilities/phone-main.json`
//! name the same commands.

use serde_json::Value;
use tauri::ipc::Channel;
use tauri::State;

use crate::link_failure::LinkFailure;
use crate::paired_mac::PairedMacView;
use crate::phone_session::PhoneSession;

#[tauri::command]
pub(crate) fn phone_paired(session: State<'_, PhoneSession>) -> Option<PairedMacView> {
    session.paired()
}

#[tauri::command]
pub(crate) async fn phone_pair(
    session: State<'_, PhoneSession>,
    address: String,
    code: String,
    device_name: String,
) -> Result<PairedMacView, LinkFailure> {
    session.pair(&address, &code, &device_name).await
}

#[tauri::command]
pub(crate) fn phone_forget(session: State<'_, PhoneSession>) -> Result<(), LinkFailure> {
    session.forget()
}

#[tauri::command]
pub(crate) async fn phone_graphql_execute(
    session: State<'_, PhoneSession>,
    request: String,
) -> Result<String, LinkFailure> {
    session.execute(request).await
}

#[tauri::command]
pub(crate) async fn phone_graphql_subscribe(
    session: State<'_, PhoneSession>,
    subscription_id: String,
    request: String,
    on_frame: Channel<String>,
) -> Result<String, LinkFailure> {
    // A frame that cannot be delivered belongs to a page that is gone, and a
    // new page ends the old streams.
    let sink = Box::new(move |frame| drop(on_frame.send(frame)));
    session.subscribe(&subscription_id, &request, sink).await
}

#[tauri::command]
pub(crate) fn phone_graphql_unsubscribe(
    session: State<'_, PhoneSession>,
    subscription_id: String,
) -> bool {
    session.unsubscribe(&subscription_id)
}

#[tauri::command]
pub(crate) async fn phone_call(
    session: State<'_, PhoneSession>,
    method: String,
    path: String,
    body: Option<Value>,
) -> Result<Value, LinkFailure> {
    session.call(&method, &path, body.as_ref()).await
}
