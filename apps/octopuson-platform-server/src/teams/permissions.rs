//! What each role in a shared workspace may do (ADR 0090).
//!
//! Every platform command has a class: it reads, makes a free change ("work"), spends (buys
//! data, starts paid work, sends e-mail, uses the AI writer), changes the workspace's sources
//! and connections ("admin"), or belongs to the owner's own account ("personal"). A test keeps
//! every command of the router in one of the lists, so a new command is closed to members
//! until it is given a class.
//!
//! A client sees only the projects opened to them, through [`CLIENT`]: read commands that take
//! the project, each checked against the client's projects. Commands that read by a domain or
//! keyword (the kept answers are shared by every project), by an id the command does not check
//! against the project, or across every project are left out on purpose.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A person's role in a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The account whose workspace it is.
    Owner,
    /// Everything but the owner's own account; manages members other than the owner.
    Admin,
    /// Works on projects and spends within the workspace's budgets.
    Editor,
    /// Reads every project.
    Viewer,
    /// Reads only the projects opened to them.
    Client,
}

impl Role {
    /// The role named `text`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "owner" => Some(Self::Owner),
            "admin" => Some(Self::Admin),
            "editor" => Some(Self::Editor),
            "viewer" => Some(Self::Viewer),
            "client" => Some(Self::Client),
            _ => None,
        }
    }

    /// Its name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Editor => "editor",
            Self::Viewer => "viewer",
            Self::Client => "client",
        }
    }

    /// Whether the role may call commands of `class`.
    pub const fn may(self, class: Class) -> bool {
        match self {
            Self::Owner => true,
            Self::Admin => !matches!(class, Class::Personal),
            Self::Editor => matches!(class, Class::Read | Class::Work | Class::Spend),
            Self::Viewer => matches!(class, Class::Read),
            Self::Client => false,
        }
    }

    /// Whether the role manages members and invitations.
    pub const fn manages(self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }
}

/// What a command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Reads, exports or prices; changes nothing.
    Read,
    /// A free change.
    Work,
    /// Buys data, starts paid work, sends e-mail or uses the AI writer.
    Spend,
    /// The workspace's sources, keys, budgets, connections and projects as a whole.
    Admin,
    /// The owner's own OctopusOn SEO account and desktop sync.
    Personal,
}

const READ: &[&str] = &[
    "account_page",
    "account_status",
    "ai_answer",
    "ai_estimate",
    "ai_mentions_estimate",
    "ai_report",
    "ai_runs",
    "ai_setup",
    "alert_setup",
    "app_info",
    "audit_findings_csv",
    "audit_hreflang",
    "audit_issue",
    "audit_links",
    "audit_outbound",
    "audit_page",
    "audit_pages",
    "audit_report",
    "audit_setup",
    "backlinks_estimate",
    "compare_snapshots",
    "content_brief",
    "content_brief_estimate",
    "content_briefs",
    "content_pages",
    "content_writing_estimate",
    "disavow_file",
    "gap_estimate",
    "get_ai_mentions",
    "get_backlinks",
    "get_category_names",
    "get_gap",
    "get_keywords",
    "get_local",
    "get_overview",
    "get_project",
    "get_research",
    "get_settings",
    "get_snapshot",
    "google_properties",
    "google_status",
    "gsc_export",
    "gsc_query",
    "gsc_report",
    "gsc_setup",
    "indexnow_setup",
    "keyword_autocomplete",
    "keyword_lists",
    "keywords_estimate",
    "link_decisions",
    "link_prospects",
    "list_ads",
    "list_alerts",
    "list_jobs",
    "list_keywords",
    "list_projects",
    "list_providers",
    "list_snapshots",
    "local_estimate",
    "local_grid",
    "local_grid_estimate",
    "local_reviews",
    "local_reviews_estimate",
    "local_runs",
    "local_setup",
    "metric_history",
    "open_url",
    "opportunities",
    "overview_estimate",
    "project_dashboard",
    "project_memory",
    "rank_estimate",
    "rank_keyword",
    "rank_places",
    "rank_report",
    "rank_runs",
    "rank_setup",
    "rank_volumes_estimate",
    "reply_estimate",
    "report_deliveries",
    "report_html",
    // Uses the month's free PDFs, then credits, on the web: still reading a report (ADR 0090).
    "report_pdf",
    "report_preview",
    "report_problem",
    "report_xlsx",
    "reports_setup",
    "research_estimate",
    "serp_cluster_estimate",
    "serp_clusters",
    "snapshot_estimate",
    "snapshot_progress",
    "snapshot_setup",
    "snapshot_xlsx",
    "suggest_ai_prompts",
    "suggested_searches",
    "usage",
    "vitals_report",
    "vitals_setup",
];

const WORK: &[&str] = &[
    "add_ai_prompts",
    "add_rank_tracker",
    "add_to_keyword_list",
    "cancel_job",
    // Adds alerts and sends their notifications.
    "check_alerts",
    "check_indexnow_key",
    "choose_business",
    "clear_jobs",
    "cluster_keyword_list",
    "create_keyword_list",
    "create_project",
    "decide_links",
    "delete_audit",
    "delete_content_brief",
    "delete_keyword_list",
    "delete_report",
    "delete_snapshot",
    "import_keyword_list",
    "mark_alerts_read",
    "note_project_memory",
    "remove_ai_prompts",
    "remove_from_keyword_list",
    "remove_link_prospect",
    "remove_rank_tracker",
    "rename_keyword_list",
    "save_ai_settings",
    "save_alert_settings",
    "save_audit_settings",
    "save_gsc_settings",
    "save_indexnow_key",
    "save_link_prospect",
    "save_local_settings",
    "save_project_memory",
    "save_rank_settings",
    "save_report",
    "save_snapshot_settings",
    // Saves a score when given a page.
    "score_content",
    "set_keyword_tags",
    "set_opportunity",
    "share_report",
    "start_gsc_sync",
    "submit_indexnow",
    "track_keywords",
    "unshare_report",
    "untrack_keywords",
    "update_project",
];

const SPEND: &[&str] = &[
    "answer_chat",
    "chat",
    "chat_setup",
    "delete_chat",
    // Writes with the workspace's AI key.
    "draft_review_reply",
    "fetch_ai_mentions",
    "fetch_backlinks",
    "fetch_category_names",
    "fetch_gap",
    "fetch_keywords",
    "fetch_local",
    "fetch_local_reviews",
    "fetch_overview",
    "fetch_rank_volumes",
    "fetch_research",
    "send_chat",
    "send_report",
    "start_ai_run",
    "start_audit",
    "start_content_brief",
    "start_content_writing",
    "start_link_watch",
    "start_local_grid",
    "start_rank_check",
    "start_serp_clustering",
    "start_snapshot",
    "start_vitals",
];

const ADMIN: &[&str] = &[
    "check_writing_server",
    "delete_project",
    "google_logout",
    "remove_key",
    "save_report_branding",
    "save_settings",
    "save_writing_server",
    "set_budget",
    "set_google_client",
    "set_key",
    "set_source_mode",
    "set_unit_price",
    "source_units",
    "start_google_login",
];

const PERSONAL: &[&str] = &[
    "account_logout",
    "set_sync",
    "start_account_login",
    "sync_choose",
    "sync_now",
    "sync_status",
];

/// The class of a platform command; `None` for one nobody gave a class.
pub fn class_of(command: &str) -> Option<Class> {
    [
        (READ, Class::Read),
        (WORK, Class::Work),
        (SPEND, Class::Spend),
        (ADMIN, Class::Admin),
        (PERSONAL, Class::Personal),
    ]
    .into_iter()
    .find(|(names, _)| names.contains(&command))
    .map(|(_, class)| class)
}

/// What a client may call, with the argument naming the project. Every other id these take is
/// checked against that project by the command itself (`WHERE project_id = ? AND id = ?`).
pub const CLIENT: &[(&str, &str)] = &[
    ("get_project", "id"),
    ("project_dashboard", "project_id"),
    ("metric_history", "project_id"),
    ("rank_setup", "project_id"),
    ("rank_runs", "project_id"),
    ("rank_report", "project_id"),
    ("rank_places", "project_id"),
    ("rank_keyword", "project_id"),
    ("audit_setup", "project_id"),
    ("audit_report", "project_id"),
    ("audit_issue", "project_id"),
    ("audit_outbound", "project_id"),
    ("audit_links", "project_id"),
    ("audit_findings_csv", "project_id"),
    ("audit_hreflang", "project_id"),
    ("audit_pages", "project_id"),
    ("audit_page", "project_id"),
    ("ai_setup", "project_id"),
    ("ai_runs", "project_id"),
    ("ai_report", "project_id"),
    ("ai_answer", "project_id"),
    // Targets come from the project itself (`ai.rs`, `mentions_question`).
    ("get_ai_mentions", "project_id"),
    ("ai_mentions_estimate", "project_id"),
    ("gsc_setup", "project_id"),
    ("gsc_report", "project_id"),
    ("gsc_query", "project_id"),
    ("gsc_export", "project_id"),
    ("local_setup", "project_id"),
    ("local_runs", "project_id"),
    ("local_grid", "project_id"),
    ("local_reviews", "project_id"),
    ("vitals_setup", "project_id"),
    ("vitals_report", "project_id"),
    ("snapshot_setup", "project_id"),
    ("list_snapshots", "project_id"),
    ("get_snapshot", "project_id"),
    ("compare_snapshots", "project_id"),
    ("snapshot_xlsx", "project_id"),
    ("reports_setup", "project_id"),
    ("report_html", "project_id"),
    ("report_xlsx", "project_id"),
    ("report_pdf", "project_id"),
];

/// What a client may call without a project: the program's version, and lists the gate cuts
/// down to the client's projects.
pub const CLIENT_UNSCOPED: &[&str] = &["app_info", "list_projects", "list_jobs"];

/// The pages a role sees (the interface hides the others; the server refuses their commands).
pub fn pages_of(role: Role) -> &'static [&'static str] {
    const CLIENT_PAGES: &[&str] = &[
        "dashboard",
        "project",
        "rank",
        "local",
        "audit",
        "ai",
        "gsc",
        "snapshots",
        "reports",
        "settings",
    ];
    const MEMBER_PAGES: &[&str] = &[
        "dashboard",
        "project",
        "overview",
        "keywords",
        "backlinks",
        "gap",
        "content",
        "rank",
        "local",
        "audit",
        "ai",
        "gsc",
        "snapshots",
        "reports",
        "settings",
    ];
    const ALL_PAGES: &[&str] = &[
        "dashboard",
        "project",
        "overview",
        "keywords",
        "backlinks",
        "gap",
        "content",
        "rank",
        "local",
        "audit",
        "ai",
        "gsc",
        "snapshots",
        "reports",
        "sources",
        "settings",
    ];
    match role {
        Role::Owner | Role::Admin => ALL_PAGES,
        Role::Editor | Role::Viewer => MEMBER_PAGES,
        Role::Client => CLIENT_PAGES,
    }
}

/// A member's way into a workspace: their role, and for a client the projects opened to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    /// The role.
    pub role: Role,
    /// The projects a client sees (unused for other roles).
    pub projects: Vec<i64>,
}

impl Access {
    /// The owner's way into their own workspace.
    pub fn owner() -> Self {
        Self {
            role: Role::Owner,
            projects: Vec::new(),
        }
    }

    /// Why `command` with `arguments` is refused, or `None` when it may run.
    pub fn refusal(&self, command: &str, arguments: &Value) -> Option<String> {
        let role = self.role.as_str();
        if self.role == Role::Client {
            if CLIENT_UNSCOPED.contains(&command) {
                return None;
            }
            let Some((_, key)) = CLIENT.iter().find(|(name, _)| *name == command) else {
                return Some(format!("a client of this workspace cannot use `{command}`"));
            };
            let project = arguments.get(*key).and_then(Value::as_i64);
            return match project {
                Some(project) if self.projects.contains(&project) => None,
                _ => Some("this project is not open to you".to_owned()),
            };
        }
        match class_of(command) {
            Some(class) if self.role.may(class) => None,
            Some(_) => Some(format!(
                "your role in this workspace ({role}) cannot use `{command}`"
            )),
            None if self.role == Role::Owner => None,
            None => Some(format!("`{command}` is not open to members of a workspace")),
        }
    }

    /// `answer` cut down to what the member may see (a client's projects and their jobs).
    pub fn filter(&self, command: &str, answer: Value) -> Value {
        if self.role != Role::Client {
            return answer;
        }
        let key = match command {
            "list_projects" => "id",
            "list_jobs" => "project_id",
            _ => return answer,
        };
        match answer {
            Value::Array(rows) => Value::Array(
                rows.into_iter()
                    .filter(|row| {
                        row.get(key)
                            .and_then(Value::as_i64)
                            .is_some_and(|id| self.projects.contains(&id))
                    })
                    .collect(),
            ),
            _ => Value::Array(Vec::new()),
        }
    }

    /// Whether a job event (its JSON) is one the member may see.
    pub fn sees_job(&self, job: &str) -> bool {
        if self.role != Role::Client {
            return true;
        }
        serde_json::from_str::<Value>(job)
            .ok()
            .and_then(|job| job.get("project_id").and_then(Value::as_i64))
            .is_some_and(|id| self.projects.contains(&id))
    }
}
