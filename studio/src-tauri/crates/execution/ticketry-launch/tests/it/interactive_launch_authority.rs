//! An interactive launch may name identities. It may not name its own launch
//! policy: the provider catalog, the launch binding, the document registry,
//! and the canonical prompt shapes decide what a run is allowed to start with.

use std::path::Path;
use std::process::Command;

use sea_orm::ConnectionTrait;
use ticketry_launch::{InteractiveLaunchAuthority, TerminalLaunchKind};
use ticketry_provider::{
    provider_contract, DirectoryTrustContext, DirectoryTrustInspection, DirectoryTrustPreparation,
    Provider,
};

use crate::launch_fixture::{
    caller_request, fixture, DOCUMENT, MODULE, PROJECT, STATE, TASK, TYPE,
};

#[test]
fn worktree_launch_trust_uses_disposable_provider_state() {
    let state = tempfile::tempdir().unwrap();
    let trust_file = state.path().join("gemini-trust.json");
    assert!(Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "interactive_launch_authority::worktree_launch_trust_child",
            "--ignored",
            "--nocapture",
        ])
        .env("TICKETRY_WORKTREE_TRUST_TEST_FILE", &trust_file)
        .env("GEMINI_CLI_TRUSTED_FOLDERS_PATH", trust_file)
        .status()
        .unwrap()
        .success());
}

#[tokio::test]
#[ignore]
async fn worktree_launch_trust_child() {
    let Some(trust_file) = std::env::var_os("TICKETRY_WORKTREE_TRUST_TEST_FILE") else {
        return;
    };
    assert_eq!(
        std::env::var_os("GEMINI_CLI_TRUSTED_FOLDERS_PATH").as_deref(),
        Some(trust_file.as_os_str()),
    );
    let fixture = fixture().await;
    let checkout = Path::new(&fixture.folder).join("external-worktree");
    std::fs::create_dir(&checkout).unwrap();
    fixture
        .database
        .execute_unprepared(&format!(
            r#"
        UPDATE worktracker_provider SET activated = 1 WHERE slug = 'gemini';
        INSERT INTO worktrees VALUES (
            '71000000000000000000000000000000', '{TASK}', 'meml', '{PROJECT}',
            '{MODULE}', 965, '{module}', '{checkout}', 'wt/CODIN-965-resolve-launch-policy',
            'main', 'base', 'active', 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, NULL
        );
    "#,
            module = fixture.folder,
            checkout = checkout.display()
        ))
        .await
        .unwrap();

    let mut unattended = caller_request(TerminalLaunchKind::Automation);
    unattended.provider = Some("gemini".to_owned());
    let refusal = fixture.authority.resolve(&unattended).await.unwrap_err();
    assert!(refusal
        .to_string()
        .contains("worktree_trust_approval_required"));
    assert!(refusal.to_string().contains(checkout.to_str().unwrap()));

    let provider = provider_contract(Provider::Gemini);
    let context = DirectoryTrustContext {
        directory: &checkout,
        trust_file: None,
        executable: None,
    };
    let DirectoryTrustInspection::ApprovalRequired(approval) =
        provider.inspect_directory_trust(context)
    else {
        panic!("fresh external Worktree must require approval");
    };
    assert_eq!(
        provider.prepare_directory_trust(context, Some(&approval)),
        DirectoryTrustPreparation::Prepared,
    );
    fixture.authority.resolve(&unattended).await.unwrap();

    const CHILD: &str = "60000000000000000000000000000001";
    fixture
        .database
        .execute_unprepared(&format!(
            r#"
        INSERT INTO worktracker_issue (id, project_id, type, issue_type_id, parent_id, module_id, state_id, state_revision, name, sequence_id, is_archived, rank, description, workspace_tab_order, created_at, updated_at) VALUES ('{CHILD}', '{PROJECT}', 'task', '{TYPE}', '{TASK}', '{MODULE}', '{STATE}', 0,
             'Shared child', 966, 0, 'O', '', '[]', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
    "#
        ))
        .await
        .unwrap();
    let mut shared = caller_request(TerminalLaunchKind::Task);
    shared.issue_id = CHILD.to_owned();
    shared.target_id = CHILD.to_owned();
    shared.working_directory_identity = format!("task:{CHILD}");
    shared.provider = Some("gemini".to_owned());
    fixture.authority.resolve(&shared).await.unwrap();
}

#[tokio::test]
async fn agy_worktree_launch_does_not_require_directory_trust() {
    let fixture = fixture().await;
    let checkout = Path::new(&fixture.folder).join("agy-worktree");
    std::fs::create_dir(&checkout).unwrap();
    fixture
        .database
        .execute_unprepared(&format!(
            r#"
        INSERT INTO worktracker_provider VALUES
            ('70000000000000000000000000000003', 'agy', 1, 1);
        INSERT INTO worktrees VALUES (
            '71000000000000000000000000000001', '{TASK}', 'meml', '{PROJECT}',
            '{MODULE}', 965, '{module}', '{checkout}', 'wt/CODIN-965-agy-launch',
            'main', 'base', 'active', 0, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, NULL
        );
    "#,
            module = fixture.folder,
            checkout = checkout.display()
        ))
        .await
        .unwrap();

    let mut request = caller_request(TerminalLaunchKind::Task);
    request.provider = Some("agy".to_owned());

    let resolved = fixture.authority.resolve(&request).await.unwrap();
    assert_eq!(resolved.provider.as_deref(), Some("agy"));
}

#[tokio::test]
async fn a_manual_task_launch_keeps_ticket_context_without_the_workflow_prompt() {
    let fixture = fixture().await;

    let resolved = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Task))
        .await
        .expect("resolve an interactive task launch");

    assert_eq!(resolved.provider.as_deref(), Some("codex"));
    assert_eq!(resolved.model.as_deref(), Some("gpt-5.6"));
    assert_eq!(resolved.reasoning.as_deref(), Some("high"));
    assert_eq!(resolved.required_skills, ["tdd"]);
    assert_eq!(
        resolved.policy_reference.as_deref(),
        Some("launch-binding:1")
    );
    assert_eq!(resolved.design_directory_identity, None);
    assert_eq!(resolved.document_relative_path, None);
    let prompt = resolved.prompt.expect("a task launch carries a prompt");
    assert!(prompt.starts_with(
        "Stage skills:\nUse these skills for this stage: [\"tdd\",\"quote \\\"and\\\\slash\\\"\"]\n\nWork item context (factual):"
    ));
    for expected in [
        "Source: WorkTracker (ticket #965)",
        "Task: Resolve launch policy",
        "State: Implement",
        "Type: Implementation",
        "Description:\nFirst\n\nSecond",
        // The caller's free text stays user input, never authority.
        "Additional user instructions:\ncaller text",
        "Design directory: spec/terminal--50000000/T965--resolve-launch-policy",
    ] {
        assert!(prompt.contains(expected), "prompt is missing {expected:?}");
    }
    assert!(!prompt.contains("Selected workflow prompt:"));
    assert!(!prompt.contains("Only this child's agreed slice."));
    assert!(!prompt.contains("caller-chosen"));
}

#[tokio::test]
async fn an_automation_launch_keeps_the_workflow_prompt_and_ticket_description() {
    let fixture = fixture().await;

    let resolved = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Automation))
        .await
        .expect("resolve an automation launch");

    let prompt = resolved
        .prompt
        .expect("an automation launch carries a prompt");
    assert!(prompt.starts_with(
        "Selected workflow prompt:\nOnly this child's agreed slice.\n\nStage skills:\nUse these skills for this stage: [\"tdd\",\"quote \\\"and\\\\slash\\\"\"]\n\nWork item context (factual):"
    ));
    assert!(prompt.contains("Description:\nFirst\n\nSecond"));
}

#[tokio::test]
async fn the_picker_still_chooses_the_agent_and_the_catalog_still_governs_it() {
    let fixture = fixture().await;
    let mut picked = caller_request(TerminalLaunchKind::Task);
    picked.provider = Some("claude".to_owned());

    let resolved = fixture.authority.resolve(&picked).await.unwrap();
    assert_eq!(resolved.provider.as_deref(), Some("claude"));
    // A picked agent selects the provider; it never smuggles in a model.
    assert_eq!(resolved.model, None);
    assert_eq!(resolved.required_skills, ["tdd"]);

    let mut dormant = caller_request(TerminalLaunchKind::Task);
    dormant.provider = Some("gemini".to_owned());
    assert!(fixture.authority.resolve(&dormant).await.is_err());
}

#[tokio::test]
async fn a_planning_launch_builds_the_module_planning_prompt() {
    let fixture = fixture().await;

    let resolved = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Planning))
        .await
        .expect("resolve an interactive planning launch");

    assert_eq!(resolved.provider.as_deref(), Some("codex"));
    assert_eq!(resolved.model, None);
    assert_eq!(resolved.reasoning, None);
    assert_eq!(resolved.policy_reference, None);
    assert!(resolved.required_skills.is_empty());
    let prompt = resolved.prompt.expect("a planning launch carries a prompt");
    assert!(prompt.starts_with(
        "You are a planning assistant helping design new features for the 'Terminal' module."
    ));
    for expected in [
        "Project: MAIN",
        &format!("Local Codebase: {}", fixture.folder),
        "  - #965 Resolve launch policy [Implement]",
        "Design directory: spec/terminal--50000000/planning/",
        "Do not start implementing. This is a planning session only.",
    ] {
        assert!(prompt.contains(expected), "prompt is missing {expected:?}");
    }
    assert!(!prompt.contains("caller text"));
}

#[tokio::test]
async fn an_instant_launch_uses_only_user_authored_prompt_text() {
    let fixture = fixture().await;

    let resolved = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Instant))
        .await
        .expect("resolve an interactive instant launch");

    let prompt = resolved.prompt.expect("an instant launch carries a prompt");
    assert_eq!(prompt, "caller text");

    let mut silent = caller_request(TerminalLaunchKind::Instant);
    silent.prompt = None;
    let prompt = fixture
        .authority
        .resolve(&silent)
        .await
        .expect("start an Instant conversation without a submitted request")
        .prompt;
    assert_eq!(prompt, None);
}

#[tokio::test]
async fn authority_records_the_requested_host_and_defaults_to_a_terminal() {
    let fixture = fixture().await;
    let terminal = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Instant))
        .await
        .expect("resolve a terminal instant launch");
    assert_eq!(terminal.host, ticketry_runs::RunHostKind::Terminal);

    let mut chat = caller_request(TerminalLaunchKind::Instant);
    chat.host = Some(ticketry_runs::RunHostKind::T3Thread);
    // A chat's model must be in the catalog; this one is a forged value.
    chat.model = None;
    let resolved = fixture
        .authority
        .resolve(&chat)
        .await
        .expect("resolve a chat instant launch");
    assert_eq!(resolved.host, ticketry_runs::RunHostKind::T3Thread);
    let mut applied = caller_request(TerminalLaunchKind::Instant);
    resolved.apply(&mut applied);
    assert_eq!(applied.host, Some(ticketry_runs::RunHostKind::T3Thread));
}

#[tokio::test]
async fn an_unprompted_instant_launch_uses_the_global_default_model() {
    let fixture = fixture().await;
    let mut request = caller_request(TerminalLaunchKind::Instant);
    request.provider = None;
    request.prompt = None;

    let resolved = fixture
        .authority
        .resolve(&request)
        .await
        .expect("resolve Instant from the global default");

    assert_eq!(resolved.provider.as_deref(), Some("codex"));
    assert_eq!(resolved.model.as_deref(), Some("gpt-5.6"));
    assert_eq!(resolved.reasoning.as_deref(), Some("high"));
    assert_eq!(resolved.prompt, None);
}

#[tokio::test]
async fn instant_without_a_default_distinguishes_zero_providers_from_missing_default() {
    let fixture = fixture().await;
    fixture
        .database
        .execute_unprepared(
            "UPDATE app_settings SET value = '{\"global_default\":null}' WHERE scope = 'host' AND \"key\" = 'provider_catalog'",
        )
        .await
        .unwrap();
    let mut request = caller_request(TerminalLaunchKind::Instant);
    request.provider = None;

    fixture
        .database
        .execute_unprepared("UPDATE worktracker_provider SET activated = 0")
        .await
        .unwrap();
    let error = fixture.authority.resolve(&request).await.unwrap_err();
    assert!(error
        .to_string()
        .starts_with("no_activated_providers: No activated providers"));

    fixture
        .database
        .execute_unprepared("UPDATE worktracker_provider SET activated = 1 WHERE slug = 'codex'")
        .await
        .unwrap();
    let error = fixture.authority.resolve(&request).await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "Choose a default model in Settings before starting a conversation."
    );
}

#[tokio::test]
async fn instant_settings_add_only_the_saved_standing_instructions() {
    let fixture = fixture().await;
    fixture
        .database
        .execute_unprepared(
            r#"INSERT INTO app_settings VALUES (
                'host', 'instant_launch',
                '{"initial_prompt":"Never edit generated files directly.","auto_close":true}',
                CURRENT_TIMESTAMP
            )"#,
        )
        .await
        .unwrap();

    let resolved = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Instant))
        .await
        .unwrap();
    let prompt = resolved.prompt.unwrap();

    assert_eq!(
        prompt,
        "Never edit generated files directly.\n\ncaller text"
    );
}

#[tokio::test]
async fn a_doc_chat_launch_names_the_registered_document_not_the_submitted_path() {
    let fixture = fixture().await;
    let mut request = caller_request(TerminalLaunchKind::DocumentChat);
    request.issue_id = DOCUMENT.to_owned();
    request.target_id = DOCUMENT.to_owned();

    let resolved = fixture
        .authority
        .resolve(&request)
        .await
        .expect("resolve an interactive doc-chat launch");

    assert_eq!(
        resolved.document_relative_path.as_deref(),
        Some("T965--launch/HLD.html")
    );
    assert_eq!(
        resolved.design_directory_identity.as_deref(),
        Some(DOCUMENT)
    );
    let prompt = resolved.prompt.expect("a doc-chat launch carries a prompt");
    assert!(prompt.contains("Target document (in your working directory): T965--launch/HLD.html"));
    assert!(prompt.contains(&format!("Local Module Folder: {}", fixture.folder)));
    assert!(prompt.contains("The user's requested change:\ncaller text"));
    assert!(!prompt.contains("caller-chosen.html"));
}

#[tokio::test]
async fn a_shell_launch_has_no_agent_material_to_resolve() {
    let fixture = fixture().await;
    let mut shell = caller_request(TerminalLaunchKind::Shell);
    shell.issue_id = MODULE.to_owned();

    assert!(fixture.authority.resolve(&shell).await.is_err());
}

/// A stored workflow profile has to reach the durable launch material a manual
/// launch persists, and it outranks the global default on the way there.
#[tokio::test]
async fn a_workflow_profile_reaches_the_durable_material_ahead_of_the_global_default() {
    let fixture = fixture().await;
    fixture
        .database
        .execute_unprepared(
            r#"UPDATE app_settings SET value =
                '{"global_default":{"provider":"codex","profile":"global"}}'
               WHERE "key" = 'provider_catalog';
               UPDATE worktracker_launchbinding SET profile = 'workflow';"#,
        )
        .await
        .unwrap();

    let mut request = caller_request(TerminalLaunchKind::Task);
    let resolved = fixture
        .authority
        .resolve(&request)
        .await
        .expect("resolve a manual task launch against a profile binding");

    assert_eq!(resolved.profile.as_deref(), Some("workflow"));
    // Codex takes a profile or a model, never both.
    assert_eq!(resolved.model, None);
    assert_eq!(resolved.reasoning, None);
    resolved.apply(&mut request);
    assert_eq!(request.profile.as_deref(), Some("workflow"));
}

/// Without a workflow profile the global default still supplies one, so no
/// launch path silently drops `--profile`.
#[tokio::test]
async fn the_global_profile_fills_a_binding_that_names_none() {
    let fixture = fixture().await;
    fixture
        .database
        .execute_unprepared(
            r#"UPDATE app_settings SET value =
                '{"global_default":{"provider":"codex","profile":"global"}}'
               WHERE "key" = 'provider_catalog'"#,
        )
        .await
        .unwrap();

    let mut request = caller_request(TerminalLaunchKind::Task);
    let resolved = fixture.authority.resolve(&request).await.unwrap();

    assert_eq!(resolved.profile.as_deref(), Some("global"));
    resolved.apply(&mut request);
    assert_eq!(request.profile.as_deref(), Some("global"));
}

#[tokio::test]
async fn task_launch_carries_stage_skill_names_from_policy_without_refusing_missing_names() {
    let fixture = fixture().await;
    fixture.database.execute_unprepared("UPDATE worktracker_launchbinding SET stage_skills = '[\"missing-stage-skill\",\"another-missing-skill\"]'").await.unwrap();
    let material = fixture
        .authority
        .resolve(&caller_request(TerminalLaunchKind::Task))
        .await
        .unwrap();
    assert_eq!(
        material.stage_skills,
        vec!["missing-stage-skill", "another-missing-skill"]
    );
}
