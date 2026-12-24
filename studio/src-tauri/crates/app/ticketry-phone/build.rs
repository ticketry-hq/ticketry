fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "phone_paired",
            "phone_pair",
            "phone_forget",
            "phone_graphql_execute",
            "phone_graphql_subscribe",
            "phone_graphql_unsubscribe",
            "phone_call",
        ]),
    ))
    .expect("build the Ticketry phone app manifest");
}
