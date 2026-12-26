use std::{env, fs, path::PathBuf};

const GHOSTTY_REVISION: &str = "332b2aefc6e72d363aa93ab6ecfc86eeeeb5ed28";

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let microphone_permission = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
            .join("native/microphone_permission.m");
        println!("cargo:rerun-if-changed={}", microphone_permission.display());
        cc::Build::new()
            .file(microphone_permission)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("ticketry_microphone_permission");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
    }

    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_LIBGHOSTTY");
    if env::var_os("CARGO_FEATURE_NATIVE_LIBGHOSTTY").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
    {
        return;
    }

    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../..");
    let native = root.join("native");
    let vendor = root.join("vendor/libghostty");
    let revision = fs::read_to_string(vendor.join("REVISION")).unwrap_or_else(|_| {
        panic!(
            "native-libghostty requires `bun run libghostty:prepare` from {}",
            root.parent().unwrap().display()
        )
    });
    assert_eq!(
        revision.trim(),
        GHOSTTY_REVISION,
        "prepared libghostty revision does not match the pinned revision"
    );

    // T3 chat tabs only: the key monitor and frame placement for chat web
    // views. Default builds compile no chat code. It links against the host unit's chord classifier.
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_AGENT_CHAT");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_DESKTOP_ACCEPTANCE");
    if env::var_os("CARGO_FEATURE_AGENT_CHAT").is_some() {
        let monitor = native.join("libghostty_chat_key_monitor.m");
        println!("cargo:rerun-if-changed={}", monitor.display());
        cc::Build::new()
            .file(monitor)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("muxed_chat_key_monitor");
        // Chat view placement, mapped like the native terminal's frame.
        let frame = native.join("agent_chat_view_frame.m");
        println!("cargo:rerun-if-changed={}", frame.display());
        cc::Build::new()
            .file(frame)
            .flag("-fobjc-arc")
            .compile("muxed_chat_view_frame");
        let ending = native.join("agent_chat_view_ending.m");
        println!("cargo:rerun-if-changed={}", ending.display());
        cc::Build::new()
            .file(ending)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("muxed_chat_view_ending");
        let store_cleanup = native.join("agent_chat_store_cleanup.m");
        println!("cargo:rerun-if-changed={}", store_cleanup.display());
        cc::Build::new()
            .file(store_cleanup)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("ticketry_chat_store_cleanup");
        println!("cargo:rustc-link-lib=framework=WebKit");
        // The acceptance driver's view and key probes ride on the same switch.
        if env::var_os("CARGO_FEATURE_DESKTOP_ACCEPTANCE").is_some() {
            let probe = native.join("agent_chat_acceptance_probe.m");
            println!("cargo:rerun-if-changed={}", probe.display());
            cc::Build::new()
                .file(probe)
                .flag("-fobjc-arc")
                .compile("muxed_chat_acceptance_probe");
        }
    }

    cc::Build::new()
        .file(native.join("libghostty_host.m"))
        .include(&native)
        .include(vendor.join("include"))
        .flag("-fno-objc-arc")
        .compile("muxed_ghostty_host");

    println!(
        "cargo:rustc-link-search=native={}",
        vendor.join("lib").display()
    );
    println!("cargo:rustc-link-lib=static=ghostty");
    for library in ["c++", "bz2", "iconv", "resolv", "z"] {
        println!("cargo:rustc-link-lib={library}");
    }
    for framework in [
        "AppKit",
        "Carbon",
        "CoreFoundation",
        "CoreGraphics",
        "CoreText",
        "Foundation",
        "IOSurface",
        "Metal",
        "QuartzCore",
        "Security",
        "UniformTypeIdentifiers",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }

    for source in [
        "libghostty_host.h",
        "libghostty_host.m",
        "libghostty_surface_owner.m",
        "libghostty_runtime.m",
        "libghostty_key_event.m",
        "libghostty_key_input.m",
        "libghostty_text_input.m",
        "libghostty_studio_chord.m",
        "libghostty_webview_composition.m",
        "libghostty_view.m",
        "libghostty_command_routing.m",
        "libghostty_view_bridge.m",
        "libghostty_view_handles.m",
        "libghostty_zoom.m",
    ] {
        println!("cargo:rerun-if-changed={}", native.join(source).display());
    }
    println!(
        "cargo:rerun-if-changed={}",
        vendor.join("REVISION").display()
    );
}
