//! Installation-owned steps, retaining their historical positions and labels.

use sea_orm::{DatabaseConnection, DbErr};

pub(super) struct NonCatalogStep {
    pub(super) step: u32,
    pub(super) label: &'static str,
    pub(super) migration_id: Option<&'static str>,
    pub(super) runner: NonCatalogMigration,
}

// Explicit declarations keep the API scanner's source inventory auditable.
#[derive(Clone, Copy)]
pub(super) enum NonCatalogMigration {
    ProjectOnboarding,
    EntrySkill,
    WorkflowColor,
    WorkspaceTabOrder,
    ModulePresentation,
    PullRequestUrl,
    WorkflowHandoff,
    LaunchProfile,
    ShipRecord,
    StageSkills,
    Tags,
    Sprints,
    SprintExecution,
    SprintRank,
    LaunchPipeline,
    StagePipeline,
    StageMerge,
    StageRecovery,
    ChatJournals,
    TicketNumbers,
    WorkspacePresence,
    SprintSuggestionProvenance,
    BoardRunPresence,
    BoardPeerLaunchConsent,
    BoardLaunchReceipts,
    AttachmentDigest,
    SprintGoalOrder,
    BoardMembership,
    BoardDesignFiles,
    BoardDesignFileLocalRoot,
    BoardDesignFileDeclinedDigest,
    BoardNumberRefillRequests,
    BoardWorkflowJournal,
    BoardWorkflowEndReceipts,
    BoardChatMoveReceipts,
    BoardChatMoveAuthority,
    BoardChatMoveRefusal,
    BoardReceivedStateMoves,
}

pub(super) const NON_CATALOG_STEPS: &[NonCatalogStep] = &[
    NonCatalogStep {
        step: 45,
        label: "0045-0046",
        migration_id: Some(ticketry_work_management::PROJECT_ONBOARDING_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::ProjectOnboarding,
    },
    NonCatalogStep {
        step: 47,
        label: "0047",
        migration_id: Some(
            ticketry_work_management::LAUNCH_BINDING_ENTRY_SKILL_MIGRATION_MIGRATION_ID,
        ),
        runner: NonCatalogMigration::EntrySkill,
    },
    NonCatalogStep {
        step: 48,
        label: "0048",
        migration_id: Some(ticketry_work_management::WORKFLOW_COLOR_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::WorkflowColor,
    },
    NonCatalogStep {
        step: 49,
        label: "0049",
        migration_id: Some(ticketry_work_management::WORKSPACE_TAB_ORDER_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::WorkspaceTabOrder,
    },
    NonCatalogStep {
        step: 50,
        label: "0050",
        migration_id: Some(ticketry_work_management::MODULE_PRESENTATION_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::ModulePresentation,
    },
    NonCatalogStep {
        step: 52,
        label: "0052",
        migration_id: Some(ticketry_workspace_runtime::PULL_REQUEST_URL_MIGRATION_ID),
        runner: NonCatalogMigration::PullRequestUrl,
    },
    NonCatalogStep {
        step: 53,
        label: "0053",
        migration_id: Some(ticketry_work_management::WORKFLOW_HANDOFF_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::WorkflowHandoff,
    },
    NonCatalogStep {
        step: 56,
        label: "0056",
        migration_id: Some(ticketry_work_management::LAUNCH_BINDING_PROFILE_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::LaunchProfile,
    },
    NonCatalogStep {
        step: 58,
        label: "0058",
        migration_id: Some(ticketry_workspace_runtime::SHIP_RECORD_MIGRATION_ID),
        runner: NonCatalogMigration::ShipRecord,
    },
    NonCatalogStep {
        step: 59,
        label: "0059",
        migration_id: Some(
            ticketry_work_management::LAUNCH_BINDING_STAGE_SKILLS_MIGRATION_MIGRATION_ID,
        ),
        runner: NonCatalogMigration::StageSkills,
    },
    NonCatalogStep {
        step: 60,
        label: "0060",
        migration_id: Some(ticketry_work_management::TAG_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::Tags,
    },
    NonCatalogStep {
        step: 63,
        label: "0063",
        migration_id: Some(ticketry_work_management::SPRINT_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::Sprints,
    },
    NonCatalogStep {
        step: 64,
        label: "0064-exec",
        migration_id: None,
        runner: NonCatalogMigration::SprintExecution,
    },
    NonCatalogStep {
        step: 65,
        label: "0065",
        migration_id: Some(ticketry_work_management::SPRINT_RANK_MIGRATION_MIGRATION_ID),
        runner: NonCatalogMigration::SprintRank,
    },
    NonCatalogStep {
        step: 66,
        label: "0066",
        migration_id: Some(ticketry_work_management::LAUNCH_BINDING_PIPELINE_MIGRATION_ID),
        runner: NonCatalogMigration::LaunchPipeline,
    },
    NonCatalogStep {
        step: 67,
        label: "0067",
        migration_id: Some(ticketry_agent_execution::PIPELINE_MIGRATION_ID),
        runner: NonCatalogMigration::StagePipeline,
    },
    NonCatalogStep {
        step: 68,
        label: "0068",
        migration_id: Some(ticketry_agent_execution::MERGE_MIGRATION_ID),
        runner: NonCatalogMigration::StageMerge,
    },
    NonCatalogStep {
        step: 69,
        label: "0069",
        migration_id: Some(ticketry_agent_execution::RECOVERY_MIGRATION_ID),
        runner: NonCatalogMigration::StageRecovery,
    },
    // The chat journals have no migration identity: their DDL is idempotent
    // and adds no entry to ORDERED_MIGRATION_IDS between 0069 and 0072.
    NonCatalogStep {
        step: 70,
        label: "0070-chat",
        migration_id: None,
        runner: NonCatalogMigration::ChatJournals,
    },
    NonCatalogStep {
        step: 72,
        label: "0072",
        migration_id: Some(ticketry_work_management::TICKET_NUMBER_MIGRATION_ID),
        runner: NonCatalogMigration::TicketNumbers,
    },
    NonCatalogStep {
        step: 73,
        label: "0073",
        migration_id: Some(ticketry_workspace_runtime::WORKSPACE_PRESENCE_MIGRATION_ID),
        runner: NonCatalogMigration::WorkspacePresence,
    },
    NonCatalogStep {
        step: 74,
        label: "0074",
        migration_id: Some(ticketry_work_management::SPRINT_SUGGESTION_PROVENANCE_MIGRATION_ID),
        runner: NonCatalogMigration::SprintSuggestionProvenance,
    },
    NonCatalogStep {
        step: 75,
        label: "0075",
        migration_id: Some(ticketry_runs::BOARD_RUN_PRESENCE_MIGRATION_ID),
        runner: NonCatalogMigration::BoardRunPresence,
    },
    NonCatalogStep {
        step: 76,
        label: "0076",
        migration_id: Some(ticketry_work_management::ATTACHMENT_DIGEST_MIGRATION_ID),
        runner: NonCatalogMigration::AttachmentDigest,
    },
    NonCatalogStep {
        step: 77,
        label: "0077",
        migration_id: Some(ticketry_work_management::SPRINT_GOAL_ORDER_MIGRATION_ID),
        runner: NonCatalogMigration::SprintGoalOrder,
    },
    NonCatalogStep {
        step: 79,
        label: "0079",
        migration_id: Some(ticketry_settings::BOARD_MEMBERSHIP_MIGRATION_ID),
        runner: NonCatalogMigration::BoardMembership,
    },
    NonCatalogStep {
        step: 78,
        label: "0078",
        migration_id: Some(ticketry_runs::BOARD_PEER_LAUNCH_CONSENT_MIGRATION_ID),
        runner: NonCatalogMigration::BoardPeerLaunchConsent,
    },
    NonCatalogStep {
        step: 80,
        label: "0080",
        migration_id: Some(ticketry_documents::BOARD_DESIGN_FILES_MIGRATION_ID),
        runner: NonCatalogMigration::BoardDesignFiles,
    },
    NonCatalogStep {
        step: 81,
        label: "0081",
        migration_id: Some(ticketry_runs::BOARD_LAUNCH_RECEIPTS_MIGRATION_ID),
        runner: NonCatalogMigration::BoardLaunchReceipts,
    },
    NonCatalogStep {
        step: 82,
        label: "0082",
        migration_id: Some(ticketry_documents::BOARD_DESIGN_FILE_LOCAL_ROOT_MIGRATION_ID),
        runner: NonCatalogMigration::BoardDesignFileLocalRoot,
    },
    NonCatalogStep {
        step: 83,
        label: "0083",
        migration_id: Some(ticketry_work_management::NUMBER_REFILL_MIGRATION_ID),
        runner: NonCatalogMigration::BoardNumberRefillRequests,
    },
    NonCatalogStep {
        step: 85,
        label: "0085",
        migration_id: Some(ticketry_work_management::BOARD_WORKFLOW_JOURNAL_MIGRATION_ID),
        runner: NonCatalogMigration::BoardWorkflowJournal,
    },
    NonCatalogStep {
        step: 86,
        label: "0086",
        migration_id: Some(ticketry_work_management::BOARD_WORKFLOW_END_RECEIPTS_MIGRATION_ID),
        runner: NonCatalogMigration::BoardWorkflowEndReceipts,
    },
    NonCatalogStep {
        step: 87,
        label: "0087",
        migration_id: Some(ticketry_runs::BOARD_CHAT_MOVE_RECEIPTS_MIGRATION_ID),
        runner: NonCatalogMigration::BoardChatMoveReceipts,
    },
    NonCatalogStep {
        step: 88,
        label: "0088",
        migration_id: Some(ticketry_runs::BOARD_CHAT_MOVE_AUTHORITY_MIGRATION_ID),
        runner: NonCatalogMigration::BoardChatMoveAuthority,
    },
    NonCatalogStep {
        step: 89,
        label: "0089",
        migration_id: Some(ticketry_runs::BOARD_CHAT_MOVE_REFUSAL_MIGRATION_ID),
        runner: NonCatalogMigration::BoardChatMoveRefusal,
    },
    NonCatalogStep {
        step: 90,
        label: "0090",
        migration_id: Some(ticketry_documents::BOARD_DESIGN_FILE_DECLINED_DIGEST_MIGRATION_ID),
        runner: NonCatalogMigration::BoardDesignFileDeclinedDigest,
    },
    NonCatalogStep {
        step: 91,
        label: "0091",
        migration_id: Some(ticketry_runs::BOARD_RECEIVED_STATE_MOVES_MIGRATION_ID),
        runner: NonCatalogMigration::BoardReceivedStateMoves,
    },
];

impl NonCatalogMigration {
    pub(super) async fn install(self, database: &DatabaseConnection) -> Result<(), DbErr> {
        match self {
            Self::ProjectOnboarding => {
                ticketry_work_management::install_project_onboarding_schema(database).await
            }
            Self::EntrySkill => {
                ticketry_work_management::install_launch_binding_entry_skill_schema(database).await
            }
            Self::WorkflowColor => {
                ticketry_work_management::install_workflow_color_schema(database).await
            }
            Self::WorkspaceTabOrder => {
                ticketry_work_management::install_workspace_tab_order_schema(database).await
            }
            Self::ModulePresentation => {
                ticketry_work_management::install_module_presentation_schema(database).await
            }
            Self::PullRequestUrl => {
                ticketry_workspace_runtime::install_pull_request_url_migration(database).await
            }
            Self::WorkflowHandoff => {
                ticketry_work_management::install_workflow_handoff_schema(database).await
            }
            Self::LaunchProfile => {
                ticketry_work_management::install_launch_binding_profile_schema(database).await
            }
            Self::ShipRecord => {
                ticketry_workspace_runtime::install_ship_record_migration(database).await
            }
            Self::StageSkills => {
                ticketry_work_management::install_launch_binding_stage_skills_schema(database).await
            }
            Self::Tags => ticketry_work_management::install_tag_schema(database).await,
            Self::Sprints => ticketry_work_management::install_sprint_schema(database).await,
            Self::SprintExecution => {
                ticketry_work_management::install_sprint_execution_schema(database).await
            }
            Self::SprintRank => {
                ticketry_work_management::install_sprint_rank_schema(database).await
            }
            Self::LaunchPipeline => {
                ticketry_work_management::install_launch_binding_pipeline_schema(database).await
            }
            Self::StagePipeline => {
                ticketry_agent_execution::install_stage_pipeline_schema(database).await
            }
            Self::StageMerge => {
                ticketry_agent_execution::install_stage_pipeline_schema(database).await
            }
            Self::StageRecovery => {
                ticketry_agent_execution::install_stage_pipeline_schema(database).await
            }
            Self::TicketNumbers => {
                ticketry_work_management::install_ticket_number_schema(database).await
            }
            Self::WorkspacePresence => {
                ticketry_workspace_runtime::install_workspace_presence(database).await
            }
            Self::BoardLaunchReceipts => {
                ticketry_runs::install_board_launch_receipts(database).await?;
                ticketry_board_sync::refresh_board_run_capture(database).await
            }
            Self::BoardPeerLaunchConsent => {
                ticketry_runs::install_board_peer_launch_consent(database).await
            }
            Self::BoardRunPresence => ticketry_runs::install_board_run_presence(database).await,
            Self::AttachmentDigest => {
                ticketry_work_management::install_attachment_digest(database).await
            }
            Self::BoardMembership => {
                ticketry_settings::install_board_membership_schema(database).await
            }
            Self::BoardDesignFiles => {
                ticketry_documents::install_board_design_files(database).await
            }
            Self::BoardNumberRefillRequests => {
                ticketry_work_management::install_number_refill_schema(database).await
            }
            Self::BoardDesignFileLocalRoot => {
                ticketry_documents::install_board_design_file_local_root(database).await
            }
            Self::BoardDesignFileDeclinedDigest => {
                ticketry_documents::install_board_design_file_declined_digest(database).await
            }
            Self::SprintGoalOrder => {
                ticketry_work_management::install_sprint_goal_order(database).await
            }
            Self::SprintSuggestionProvenance => {
                ticketry_work_management::install_sprint_suggestion_provenance(database).await
            }
            Self::BoardWorkflowJournal => {
                ticketry_work_management::install_board_workflow_journal(database).await
            }
            Self::BoardWorkflowEndReceipts => {
                ticketry_work_management::install_board_workflow_end_receipts(database).await
            }
            Self::BoardChatMoveReceipts
            | Self::BoardChatMoveAuthority
            | Self::BoardChatMoveRefusal => {
                ticketry_runs::install_board_chat_move_receipts(database).await
            }
            Self::ChatJournals => ticketry_runs::install_chat_journal_schema(database).await,
            Self::BoardReceivedStateMoves => {
                ticketry_runs::install_board_received_state_moves(database).await
            }
        }
    }
}
