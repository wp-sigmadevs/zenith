use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use settings_macros::MergeFrom;

/// Settings for Zenith-only features.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithSettingsContent {
    /// Settings for the Zenith welcome screen.
    pub welcome: Option<ZenithWelcomeSettingsContent>,
    /// Settings for PHP inspections (PHPCS and PHPStan).
    pub inspections: Option<ZenithInspectionsSettingsContent>,
    /// Settings for the TODO panel.
    pub todo: Option<ZenithTodoSettingsContent>,
    /// Settings for Local History.
    pub local_history: Option<ZenithLocalHistorySettingsContent>,
    /// Settings for the External Libraries project panel section.
    pub external_libraries: Option<ZenithExternalLibrariesSettingsContent>,
    /// Settings for the New-from-template popup.
    pub templates: Option<ZenithTemplatesSettingsContent>,

    /// Settings for the tool window rails.
    pub rails: Option<ZenithRailsSettingsContent>,

    /// Settings for Zenith's window chrome.
    pub ui: Option<ZenithUiSettingsContent>,

    /// Settings for Zenith's title bar additions.
    pub title_bar: Option<ZenithTitleBarSettingsContent>,

    /// Settings for Zenith's editor look.
    pub look: Option<ZenithLookSettingsContent>,

    /// Settings for Search Everywhere.
    pub search: Option<ZenithSearchSettingsContent>,
    /// Settings for the WordPress Hooks tool window.
    pub wordpress: Option<ZenithWordPressSettingsContent>,
    /// Settings for the Laravel tool window.
    pub laravel: Option<ZenithLaravelSettingsContent>,
    /// Settings for the Next.js tool window.
    pub nextjs: Option<ZenithNextJsSettingsContent>,
    /// Settings for the hover card.
    pub hover_card: Option<ZenithHoverCardSettingsContent>,
    /// Settings for agent review.
    pub agent_review: Option<ZenithAgentReviewSettingsContent>,
    /// Settings for the IDE server that external agents connect to.
    pub ide_server: Option<ZenithIdeServerSettingsContent>,
    /// Settings for scratch files.
    pub scratches: Option<ZenithScratchesSettingsContent>,
    /// Settings for Deployment (Remote Host tool window).
    pub deploy: Option<ZenithDeploySettingsContent>,
    /// Settings for PHP tools.
    pub php_tools: Option<ZenithPhpToolsSettingsContent>,
    /// Settings for the navigation bar.
    pub navbar: Option<ZenithNavbarSettingsContent>,
    /// Settings for the editor's right-click menu.
    pub editor_menu: Option<ZenithEditorMenuSettingsContent>,
    /// Settings for the tab right-click menu.
    pub tab_menu: Option<ZenithTabMenuSettingsContent>,
    /// Settings for the inspection widget at the end of the tab bar.
    pub inspection_widget: Option<ZenithInspectionWidgetSettingsContent>,
    /// Settings for opening a project from the file dialog.
    pub open_project: Option<ZenithOpenProjectSettingsContent>,
    /// Settings for the empty editor pane.
    pub empty_editor: Option<ZenithEmptyEditorSettingsContent>,
    /// Settings for the startup splash card.
    pub splash: Option<ZenithSplashSettingsContent>,
    /// Settings for update checks.
    pub updates: Option<ZenithUpdatesSettingsContent>,
    /// Settings for the terminal.
    pub terminal: Option<ZenithTerminalSettingsContent>,
    /// Settings for syncing settings through a secret GitHub gist: unlisted, but anyone with the
    /// link can read it; the contents are encrypted.
    pub sync: Option<ZenithSyncSettingsContent>,
}

/// Settings for the terminal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithTerminalSettingsContent {
    /// Whether saved terminal tabs come back after a restart, and when their shells start.
    /// "when_opened": tabs and splits come back at once, the shell of the tab in front starts at
    /// launch, and each other shell starts when you open its tab. "off": saved terminals are not restored (an open terminal panel still starts one
    /// fresh shell at launch, as Zed does). "at_startup": every saved terminal starts its shell
    /// at launch (what Zed does).
    ///
    /// Default: when_opened
    pub restore: Option<ZenithTerminalRestore>,
    /// Whether each terminal tab shows its last 1,000 lines again after a restart. The text is
    /// saved on this computer, in a file that only your account can read; it can contain
    /// passwords or keys that were shown in the terminal. Turning this off deletes the saved
    /// text. Has no effect when `restore` is "off".
    ///
    /// Default: true
    pub restore_text: Option<bool>,
    /// Whether quitting, restarting or closing a window or a terminal tab asks first when a
    /// terminal is busy: an agent that is working, or a program such as `npm` that is running (an
    /// idle shell, `tmux`, `less` and `top` never ask). An agent that waits for you asks only when
    /// you close its tab.
    ///
    /// Default: true
    pub confirm_quit_with_running: Option<bool>,
    /// Whether Zenith gives zsh a built-in prompt (macOS, local terminals). "auto": the prompt
    /// shows unless your own setup already has one (a PROMPT set in `.zshrc`, Oh My Zsh,
    /// powerlevel10k, starship, pure, spaceship or prezto). "off": your shell starts untouched.
    /// Applies to terminals opened afterwards.
    ///
    /// Default: auto
    pub prompt: Option<ZenithTerminalPrompt>,
}

/// Whether Zenith's built-in zsh prompt may apply.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, MergeFrom)]
#[serde(rename_all = "snake_case")]
pub enum ZenithTerminalPrompt {
    /// Apply unless the user's own setup already has a prompt.
    Auto,
    /// Never apply.
    Off,
}

/// Whether and when saved terminal tabs come back after a restart.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, MergeFrom)]
#[serde(rename_all = "snake_case")]
pub enum ZenithTerminalRestore {
    /// Restore nothing.
    Off,
    /// Restore tabs and splits; start the shell of the tab in front at launch, and each other
    /// shell when its tab is opened.
    WhenOpened,
    /// Restore tabs and start every shell at launch.
    AtStartup,
}

/// Settings for update checks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithUpdatesSettingsContent {
    /// Whether Zenith checks GitHub Releases in the background (60 seconds after launch, then
    /// every 4 hours). "Check for Updates" always works.
    ///
    /// Default: true
    pub check_automatically: Option<bool>,
    /// Whether pre-release versions are offered too. When unset, they are offered only while
    /// the running Zenith is itself a pre-release; an explicit value always wins.
    ///
    /// Default: unset
    pub beta: Option<bool>,
}

/// Settings for the startup splash card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithSplashSettingsContent {
    /// Whether the splash card shows while Zenith starts. Read from the settings file before
    /// the app's settings load, so a change applies on the next start.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the empty editor pane.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithEmptyEditorSettingsContent {
    /// Whether an empty editor pane lists Search Everywhere, Go to File, Recent Files and Open
    /// Project with a "drop a file" tip. They are always left out of a pane too short to fit them.
    ///
    /// Default: true
    pub hints: Option<bool>,
}

/// Settings for opening a project from the file dialog.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithOpenProjectSettingsContent {
    /// Where a folder opened with Open goes when this window already has a project. Unset: ask.
    /// "Tools > Confirm Window to Open Project In" forgets a saved choice.
    ///
    /// Default: null
    pub window: Option<ZenithOpenProjectWindow>,
}

/// Where a folder opened from a window that already has a project goes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, MergeFrom)]
#[serde(rename_all = "snake_case")]
pub enum ZenithOpenProjectWindow {
    /// Ask every time.
    Ask,
    /// Add the folder and switch to it in this window.
    ThisWindow,
    /// Open the folder in a new window.
    NewWindow,
    /// Add the folder to this window's project.
    Attach,
}

/// Settings for the inspection widget at the end of the tab bar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithInspectionWidgetSettingsContent {
    /// Whether the tab bar shows the active file's error, warning and weak warning counts with
    /// previous/next problem buttons.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the tab right-click menu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithTabMenuSettingsContent {
    /// Whether the tab right-click menu uses Zenith's layout (Close Tabs to the Left, Copy
    /// Path/Reference, Open In and so on) instead of the upstream list.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the editor's right-click menu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithEditorMenuSettingsContent {
    /// Whether the editor's right-click menu uses Zenith's layout (Go To, Folding, Refactor
    /// and so on) instead of the upstream list. Takes effect after a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the navigation bar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithNavbarSettingsContent {
    /// Whether the navigation bar (project › folder › file › symbol) sits at the left of the
    /// status bar. Takes effect after a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for Deployment. Upload on save is a per-server option, never a setting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithDeploySettingsContent {
    /// Whether the Remote Host tool window and Deployment actions are offered. Read at startup.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Where the Remote Host tool window docks.
    ///
    /// Default: right
    pub dock: Option<crate::DockPosition>,
}

/// Settings for PHP tools.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithPhpToolsSettingsContent {
    /// Absolute path of the PHP command line interpreter that tools and inspections run,
    /// tried before every PHP found on this machine. Read from user settings only: a
    /// binary chosen by a project would run its code.
    ///
    /// Default: null
    pub php_binary: Option<String>,
}

/// Settings for agent review.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithAgentReviewSettingsContent {
    /// Whether each AI agent turn records local-history checkpoints of the
    /// files it edits and its changes are offered for review.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the IDE server (MCP) that external agents connect to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithIdeServerSettingsContent {
    /// Whether this window serves agents on 127.0.0.1.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// The port of the HTTP listener (see `mcp_http`); 0 picks a free port each start. Set a fixed
    /// one when an MCP client's config names the URL. Changing it restarts the server.
    ///
    /// Default: 0
    pub port: Option<u16>,
    /// Whether to write a Claude Code lock file in ~/.claude/ide and listen for it (WebSocket).
    ///
    /// Default: true
    pub claude_code_lockfile: Option<bool>,
    /// Whether to also serve MCP over HTTP on 127.0.0.1 for other MCP clients such as Codex.
    /// Clients send the token written to the `ide_server/mcp_token` file in Zenith's data folder
    /// as a bearer token, and are asked before they get anything.
    ///
    /// Default: false
    pub mcp_http: Option<bool>,
}

/// Settings for the New-from-template popup.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithTemplatesSettingsContent {
    /// Whether the New popup (file templates) is offered. Takes effect after a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the tool window rails.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithRailsSettingsContent {
    /// Whether tool window buttons sit in rails down each side of the window instead of
    /// the status bar. Takes effect after a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,

    /// Whether each tool window icon in the rails has its name under it.
    ///
    /// Default: false
    pub labels: Option<bool>,
}

/// Settings for Zenith's window chrome.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithUiSettingsContent {
    /// Whether the editor, docks and bottom panel are drawn as separate rounded islands.
    /// Takes effect after a restart.
    ///
    /// Default: true
    pub islands: Option<bool>,
}

/// Settings for Zenith's title bar additions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithTitleBarSettingsContent {
    /// Whether the title bar shows the project badge, search box, run controls and agent chip.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for Zenith's editor look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithLookSettingsContent {
    /// Whether Zenith's icon theme, hint pills, AI bulb actions, hover card and indent
    /// status item are installed. Takes effect after a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for Search Everywhere.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithSearchSettingsContent {
    /// Whether Search Everywhere, Find in Files, Show Usages and the Switcher actions are
    /// registered. Takes effect after a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the WordPress Hooks tool window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithWordPressSettingsContent {
    /// Whether the WordPress Hooks tool window is offered for trusted WordPress projects.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Where the WordPress Hooks tool window docks.
    ///
    /// Default: right
    pub dock: Option<crate::DockPosition>,
}

/// Settings for the Laravel tool window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithLaravelSettingsContent {
    /// Whether the Laravel tool window (routes and views) is offered for trusted Laravel projects.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Where the Laravel tool window docks.
    ///
    /// Default: right
    pub dock: Option<crate::DockPosition>,
}

/// Settings for the Next.js tool window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithNextJsSettingsContent {
    /// Whether the Next.js tool window (App Router routes) is offered for trusted Next.js projects.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Where the Next.js tool window docks.
    ///
    /// Default: right
    pub dock: Option<crate::DockPosition>,
}

/// Settings for the hover card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithHoverCardSettingsContent {
    /// Whether hovering shows one card holding the diagnostic and the
    /// documentation, instead of separate popovers.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for the External Libraries project panel section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithExternalLibrariesSettingsContent {
    /// Whether vendor/, node_modules/ and WordPress core are moved under an
    /// "External Libraries" node in the project panel.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Absolute folders to treat as libraries: project-local settings, tasks, debug configs
    /// and editorconfig files inside them are never loaded. Read from user settings only.
    ///
    /// Default: []
    pub paths: Option<Vec<String>>,
}

/// Settings for the Zenith welcome screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithWelcomeSettingsContent {
    /// Whether to show the Zenith welcome screen instead of the upstream
    /// onboarding and welcome pages.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Settings for PHP inspections.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithInspectionsSettingsContent {
    /// Whether PHP inspections run and their actions are registered. Takes effect after
    /// a restart.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Whether PHPCS runs.
    ///
    /// Default: true
    pub phpcs: Option<bool>,
    /// Whether PHPStan runs. It only runs in projects that have a PHPStan config.
    ///
    /// Default: true
    pub phpstan: Option<bool>,
    /// Whether saving a PHP file runs the analyzers on it.
    ///
    /// Default: true
    pub run_on_save: Option<bool>,
    /// How many files "Inspect changed files" analyzes at once.
    ///
    /// Default: 2
    pub max_parallel: Option<u32>,
}

/// Settings for the TODO panel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithTodoSettingsContent {
    /// Regex patterns, matched case-insensitively inside comments.
    ///
    /// Default: ["\\bTODO\\b", "\\bFIXME\\b", "\\bHACK\\b", "\\bXXX\\b", "@todo", "shortcut:"]
    pub patterns: Option<Vec<String>>,
    /// Whether TODO markers are coloured in the editor.
    ///
    /// Default: true
    pub highlight: Option<bool>,
    /// Which files the TODO panel lists when it opens.
    ///
    /// Default: project
    pub scope: Option<ZenithTodoScope>,
    /// Where the TODO panel docks.
    ///
    /// Default: bottom
    pub dock: Option<crate::DockPosition>,
    /// Whether the TODO panel, its editor colouring and the commit warning are on.
    ///
    /// Default: true
    pub enabled: Option<bool>,
}

/// Which files the TODO panel lists.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema, MergeFrom)]
#[serde(rename_all = "snake_case")]
pub enum ZenithTodoScope {
    /// Every file in the project.
    Project,
    /// The file in the active editor.
    CurrentFile,
    /// Files git reports as changed.
    ChangedFiles,
}

/// Settings for Local History.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithLocalHistorySettingsContent {
    /// Whether file revisions are recorded when a file is opened or saved.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// How many days a revision is kept.
    ///
    /// Default: 14
    pub retention_days: Option<u32>,
    /// Size cap of the history database in megabytes; the oldest revisions go first.
    ///
    /// Default: 500
    pub max_db_size_mb: Option<u64>,
    /// Files larger than this many kilobytes are not recorded.
    ///
    /// Default: 2048
    pub max_file_size_kb: Option<u64>,
    /// Whether a change made to a file on disk by something else (a git
    /// checkout, a formatter, another tool) is recorded as a revision.
    ///
    /// Default: true
    pub snapshot_external_changes: Option<bool>,
}

/// Settings for scratch files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithScratchesSettingsContent {
    /// Whether the Scratches tool window and scratch actions are offered.
    ///
    /// Default: true
    pub enabled: Option<bool>,
    /// Absolute folder that holds scratch files, instead of the default one in the data dir.
    ///
    /// Default: null
    pub directory: Option<String>,
    /// Run commands by file extension, as a program and its arguments; `$ZED_FILE` is the
    /// scratch file. Merged over the built-in runners; an empty list disables one.
    ///
    /// Default: {}
    pub runners: Option<collections::HashMap<String, Vec<String>>>,
    /// Whether a scratch runs in the project's root folder (e.g. so PHP's
    /// `vendor/autoload.php` resolves), instead of the scratches folder.
    ///
    /// Default: true
    pub use_project_cwd: Option<bool>,
    /// Whether the project panel ends with a "Scratches and Consoles" node listing the
    /// scratch files, as in PhpStorm.
    ///
    /// Default: true
    pub project_panel_node: Option<bool>,
}

/// Settings for syncing settings through a secret GitHub gist: unlisted, but anyone with the link
/// can read it; the contents are encrypted. They belong to this machine: `zenith.sync` is never
/// uploaded and a pull never changes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
pub struct ZenithSyncSettingsContent {
    /// Whether settings sync runs on this machine.
    ///
    /// Default: false
    pub enabled: Option<bool>,
    /// Whether `settings.json` syncs.
    ///
    /// Default: true
    pub settings: Option<bool>,
    /// Whether `keymap.json` syncs.
    ///
    /// Default: true
    pub keymap: Option<bool>,
    /// Whether snippets sync.
    ///
    /// Default: true
    pub snippets: Option<bool>,
    /// Whether user themes sync.
    ///
    /// Default: true
    pub themes: Option<bool>,
    /// Whether the list of installed extensions syncs.
    ///
    /// Default: true
    pub extensions: Option<bool>,
    /// Seconds to wait after the last local change before a sync starts. Values outside
    /// 2 to 300 are brought into that range.
    ///
    /// Default: 5
    pub debounce_seconds: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_restore_values_are_snake_case() {
        for (text, mode) in [
            ("off", ZenithTerminalRestore::Off),
            ("when_opened", ZenithTerminalRestore::WhenOpened),
            ("at_startup", ZenithTerminalRestore::AtStartup),
        ] {
            let parsed: ZenithTerminalSettingsContent =
                serde_json::from_str(&format!(r#"{{"restore":"{text}"}}"#)).unwrap();
            assert_eq!(parsed.restore, Some(mode));
        }
        let unset: ZenithTerminalSettingsContent = serde_json::from_str("{}").unwrap();
        assert_eq!(unset.restore, None);
    }

    #[test]
    fn terminal_prompt_values_are_snake_case() {
        for (text, mode) in [
            ("auto", ZenithTerminalPrompt::Auto),
            ("off", ZenithTerminalPrompt::Off),
        ] {
            let parsed: ZenithTerminalSettingsContent =
                serde_json::from_str(&format!(r#"{{"prompt":"{text}"}}"#)).unwrap();
            assert_eq!(parsed.prompt, Some(mode));
        }
        let unset: ZenithTerminalSettingsContent = serde_json::from_str("{}").unwrap();
        assert_eq!(unset.prompt, None);
    }

    #[test]
    fn confirm_quit_with_running_parses_and_defaults_to_unset() {
        let off: ZenithTerminalSettingsContent =
            serde_json::from_str(r#"{"confirm_quit_with_running":false}"#).unwrap();
        assert_eq!(off.confirm_quit_with_running, Some(false));
        let unset: ZenithTerminalSettingsContent = serde_json::from_str("{}").unwrap();
        assert_eq!(unset.confirm_quit_with_running, None);
    }
}
