#[allow(unused_variables)]
impl HostApi for HarnessHost {
    fn database_upsert(
        &self,
        root: &Path,
        source: ide_plugin::PluginDataSource,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: database_upsert".into(),
        ))
    }
    fn database_remove(&self, root: &Path, id: &str) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: database_remove".into(),
        ))
    }
    fn database_sources(&self, root: &Path) -> Result<Vec<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: database_sources".into(),
        ))
    }
    fn database_credential(
        &self,
        root: &Path,
        id: &str,
        password: String,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: database_credential".into(),
        ))
    }
    fn database_connect(
        &self,
        root: &Path,
        client: &str,
        id: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: database_connect".into(),
        ))
    }
    fn lsp_request(
        &self,
        root: &Path,
        server: &str,
        method: &str,
        params: Option<String>,
        notify: bool,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<String, HostError> {
        Err(HostError::Failed(
            "harness not implemented: lsp_request".into(),
        ))
    }
    fn build_dependencies(
        &self,
        root: &Path,
        module: Option<&str>,
    ) -> Result<Vec<ide_plugin::DependencyNode>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: build_dependencies".into(),
        ))
    }
    fn build_sdks(
        &self,
        root: &Path,
        kind: Option<&str>,
    ) -> Result<Vec<ide_plugin::SdkInfo>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: build_sdks".into(),
        ))
    }
    fn build_artifacts(&self, root: &Path) -> Result<Vec<ide_plugin::ArtifactInfo>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: build_artifacts".into(),
        ))
    }
    fn mcp_stdio_command(&self, client: &str) -> Option<Vec<String>> {
        panic!("harness not implemented: mcp_stdio_command")
    }
    fn extension_contributions(&self, point: &str) -> Result<Vec<(String, String)>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: extension_contributions".into(),
        ))
    }
    fn register_run_target(
        &self,
        root: &Path,
        target: ide_plugin::PluginRunTarget,
        generation: Option<u64>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: register_run_target".into(),
        ))
    }
    fn unregister_run_target(&self, root: &Path, id: &str) {
        panic!("harness not implemented: unregister_run_target")
    }
    fn start_run(
        &self,
        client: &str,
        config: &str,
        args: Vec<String>,
        options: ide_plugin::PluginRunStartOptions,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<String, HostError> {
        Err(HostError::Failed(
            "harness not implemented: start_run".into(),
        ))
    }
    fn open_terminal_session(
        &self,
        client: &str,
        key: String,
        title: String,
        cmd: ProcessCommand,
        cwd: Option<String>,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<String, HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_terminal_session".into(),
        ))
    }
    fn write_terminal(
        &self,
        client: &str,
        key: &str,
        text: String,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: write_terminal".into(),
        ))
    }
    fn open_content_tab(
        &self,
        client: &str,
        tab: ide_plugin::ContentTab,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_content_tab".into(),
        ))
    }
    fn open_diff(
        &self,
        client: &str,
        diff: ide_plugin::FileDiff,
        file_name: Option<String>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_diff".into(),
        ))
    }
    fn reply_content_tab(
        &self,
        client: &str,
        request: &str,
        reply: ide_plugin::ContentTabReply,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: reply_content_tab".into(),
        ))
    }
    fn open_editors(&self, client: &str) -> Result<Vec<ide_plugin::OpenEditor>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_editors".into(),
        ))
    }
    fn editor_open(
        &self,
        client: &str,
        path: &Path,
        selection: Option<ide_core::Range>,
        as_text: bool,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: editor_open".into(),
        ))
    }
    fn editor_ranges(
        &self,
        client: &str,
        path: &Path,
        ranges: Vec<ide_core::Range>,
        reveal: bool,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: editor_ranges".into(),
        ))
    }
    fn search_text(
        &self,
        client: Option<&str>,
        root: &Path,
        query: ide_plugin::TextQuery,
        limit: u32,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<ide_plugin::TextSearch, HostError> {
        Err(HostError::Failed(
            "harness not implemented: search_text".into(),
        ))
    }
    fn problems(
        &self,
        client: &str,
        path: Option<&Path>,
    ) -> Result<Vec<ide_plugin::FileProblems>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: problems".into(),
        ))
    }
    fn decorations(
        &self,
        path: Option<&Path>,
        set: &str,
        items: Vec<ide_plugin::Decoration>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: decorations".into(),
        ))
    }
    fn file_decorations(
        &self,
        path: Option<&Path>,
        set: &str,
        item: Option<ide_plugin::FileDecoration>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: file_decorations".into(),
        ))
    }
    fn file_icon_decorations(
        &self,
        set: &str,
        items: Vec<(PathBuf, String)>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: file_icon_decorations".into(),
        ))
    }
    fn fork_agent_session(
        &self,
        client: &str,
        agent: &str,
        session_id: &str,
        cwd: &Path,
    ) -> Result<String, HostError> {
        Err(HostError::Failed(
            "harness not implemented: fork_agent_session".into(),
        ))
    }
    fn start_agent_task(
        &self,
        client: &str,
        provider: &str,
        prompt: &str,
        fork: Option<(&str, &Path)>,
    ) -> Result<String, HostError> {
        Err(HostError::Failed(
            "harness not implemented: start_agent_task".into(),
        ))
    }
    fn vcs_log(
        &self,
        root: &Path,
        path: Option<&str>,
        limit: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<ide_plugin::CommitInfo>, HostError> {
        Err(HostError::Failed("harness not implemented: vcs_log".into()))
    }
    fn vcs_blame(
        &self,
        client: Option<&str>,
        root: &Path,
        path: &str,
    ) -> Result<Vec<ide_plugin::BlameLine>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_blame".into(),
        ))
    }
    fn vcs_diff(
        &self,
        root: &Path,
        path: Option<&str>,
        against: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Option<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_diff".into(),
        ))
    }
    fn notify(
        &self,
        client: Option<&str>,
        level: NotificationLevel,
        title: String,
        body: String,
        actions: Vec<ide_plugin::NotificationAction>,
    ) -> Result<(), HostError> {
        self.notices
            .lock()
            .unwrap()
            .push(format!("{level:?}: {title}: {body}"));
        Ok(())
    }
    fn notify_project(
        &self,
        root: &Path,
        level: NotificationLevel,
        title: String,
        body: String,
        actions: Vec<ide_plugin::NotificationAction>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: notify_project".into(),
        ))
    }
    fn copy_to_clipboard(&self, client: Option<&str>, text: String) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: copy_to_clipboard".into(),
        ))
    }
    fn read_clipboard(
        &self,
        client: &str,
        cancel: &CancellationToken,
    ) -> Result<ide_plugin::ClipboardContent, HostError> {
        Err(HostError::Failed(
            "harness not implemented: read_clipboard".into(),
        ))
    }
    fn open_url(&self, client: Option<&str>, url: String) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_url".into(),
        ))
    }
    fn open_project(
        &self,
        client: Option<&str>,
        path: String,
        new_window: bool,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_project".into(),
        ))
    }
    fn ask(
        &self,
        client: Option<&str>,
        prompt: Prompt,
        cancel: &CancellationToken,
    ) -> Result<Option<Vec<String>>, HostError> {
        match prompt {
            Prompt::Confirm { .. } => {
                self.confirms.fetch_add(1, Ordering::SeqCst);
                Ok(self
                    .allow_overwrite
                    .load(Ordering::SeqCst)
                    .then(|| vec!["ok".into()]))
            }
            other => Err(HostError::Failed(format!(
                "unexpected UI request: {other:?}"
            ))),
        }
    }
    fn reveal_view(
        &self,
        client: Option<&str>,
        view: &str,
        allow_dialogs: bool,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: reveal_view".into(),
        ))
    }
    fn set_view_badge(
        &self,
        client: Option<&str>,
        view: &str,
        badge: Option<String>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: set_view_badge".into(),
        ))
    }
    fn open_settings(&self, client: Option<&str>, target: SettingsTarget) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_settings".into(),
        ))
    }
    fn owns_command(&self, id: &str) -> bool {
        id.starts_with("export-")
    }
    fn execute_command(
        &self,
        invocation: &Invocation,
        id: &str,
        arg: Option<String>,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<Option<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: execute_command".into(),
        ))
    }
    fn output_write(&self, channel: &str, text: Option<&str>) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: output_write".into(),
        ))
    }
    fn output_reveal(&self, client: &str, channel: &str) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: output_reveal".into(),
        ))
    }
    fn require_api(&self, what: &str, minor: u64) -> Result<(), HostError> {
        if minor <= 22 {
            Ok(())
        } else {
            Err(HostError::Invalid(format!(
                "unsupported API {minor}: {what}"
            )))
        }
    }
    fn status_item(&self, id: &str, item: Option<StatusItem>) {
        panic!("harness not implemented: status_item")
    }
    fn check_status_menu(&self, menu: &[ide_plugin::StatusMenuEntry]) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: check_status_menu".into(),
        ))
    }
    fn window_status_item(
        &self,
        client: &str,
        id: &str,
        item: Option<StatusItem>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: window_status_item".into(),
        ))
    }
    fn console_rules(&self, rules: Vec<ide_plugin::ConsoleRule>) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: console_rules".into(),
        ))
    }
    fn set_context(
        &self,
        client: Option<&str>,
        key: &str,
        value: Option<String>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: set_context".into(),
        ))
    }
    fn projects(&self) -> Vec<std::path::PathBuf> {
        vec![self.root.clone()]
    }
    fn member_roots(&self, root: &Path) -> Vec<std::path::PathBuf> {
        Vec::new()
    }
    fn symbols(
        &self,
        root: &Path,
        query: &str,
        limit: usize,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Vec<ide_plugin::SymbolInfo>, HostError> {
        Err(HostError::Failed("harness not implemented: symbols".into()))
    }
    fn buffer_text(&self, path: &Path) -> Option<String> {
        None
    }
    fn document(&self, path: &Path) -> Option<(u64, String)> {
        self.guard(path)
            .ok()
            .and_then(|()| std::fs::read_to_string(path).ok())
            .map(|s| (1, s))
    }
    fn apply_edits(
        &self,
        client: Option<&str>,
        path: &Path,
        version: u64,
        edits: Vec<ide_core::TextEdit>,
    ) -> Result<u64, HostError> {
        Err(HostError::Failed(
            "harness not implemented: apply_edits".into(),
        ))
    }
    fn storage_get(&self, key: &str) -> Result<Option<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: storage_get".into(),
        ))
    }
    fn storage_set(&self, key: &str, value: Option<String>) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: storage_set".into(),
        ))
    }
    fn storage_keys(&self, prefix: &str) -> Result<Vec<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: storage_keys".into(),
        ))
    }
    fn vcs_status(&self, root: &Path) -> Result<Option<RepositoryStatus>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_status".into(),
        ))
    }
    fn vcs_remotes(&self, root: &Path) -> Result<Vec<(String, String)>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_remotes".into(),
        ))
    }
    fn vcs_roots(&self, root: &Path) -> Result<Vec<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_roots".into(),
        ))
    }
    fn vcs_repository_at(
        &self,
        root: &Path,
        path: &str,
    ) -> Result<Option<ide_plugin::RepositoryInfo>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_repository_at".into(),
        ))
    }
    fn vcs_fetch(&self, root: &Path, cancel: &CancellationToken) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: vcs_fetch".into(),
        ))
    }
    fn pending_commit(
        &self,
        client: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Option<CommitDraft>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: pending_commit".into(),
        ))
    }
    fn set_commit_message(
        &self,
        client: Option<&str>,
        revision: u64,
        message: String,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: set_commit_message".into(),
        ))
    }
    fn find_files(
        &self,
        root: &Path,
        glob: &str,
        limit: usize,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Vec<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: find_files".into(),
        ))
    }
    fn publish_diagnostics(
        &self,
        path: &Path,
        items: Vec<ide_core::Diagnostic>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: publish_diagnostics".into(),
        ))
    }
    fn fetch(
        &self,
        request: HttpRequest,
        cancel: &CancellationToken,
    ) -> Result<HttpResponse, HostError> {
        Err(HostError::Failed("harness not implemented: fetch".into()))
    }
    fn fetch_stream(
        &self,
        request: HttpRequest,
        cancel: &CancellationToken,
    ) -> Result<HttpStreamHead, HostError> {
        Err(HostError::Failed(
            "harness not implemented: fetch_stream".into(),
        ))
    }
    fn http_stream_read(
        &self,
        id: u64,
        max: usize,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<(Vec<u8>, bool), HostError> {
        Err(HostError::Failed(
            "harness not implemented: http_stream_read".into(),
        ))
    }
    fn http_stream_close(&self, id: u64) {
        panic!("harness not implemented: http_stream_close")
    }
    fn websocket_connect(
        &self,
        root: &Path,
        request: ide_plugin::WebSocketRequest,
        timeout: Duration,
    ) -> Result<u64, HostError> {
        Err(HostError::Failed(
            "harness not implemented: websocket_connect".into(),
        ))
    }
    fn websocket_send(&self, connection: u64, bytes: Vec<u8>) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: websocket_send".into(),
        ))
    }
    fn websocket_drain(
        &self,
        connection: u64,
        limit: usize,
    ) -> Result<ide_plugin::WebSocketBatch, HostError> {
        Err(HostError::Failed(
            "harness not implemented: websocket_drain".into(),
        ))
    }
    fn websocket_close(&self, connection: u64) {
        panic!("harness not implemented: websocket_close")
    }
    fn net_ask(
        &self,
        subject: &ide_extension::ledger::Subject,
        client: Option<&str>,
        host: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<bool>, HostError> {
        Err(HostError::Failed("harness not implemented: net_ask".into()))
    }
    fn secret_is_set(&self, name: &str) -> bool {
        panic!("harness not implemented: secret_is_set")
    }
    fn secret_set(&self, name: &str, value: Option<&str>) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: secret_set".into(),
        ))
    }
    fn begin_loopback(&self, client: &str, path: &str) -> Result<(u64, String), HostError> {
        Err(HostError::Failed(
            "harness not implemented: begin_loopback".into(),
        ))
    }
    fn wait_loopback(
        &self,
        id: u64,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<Option<String>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: wait_loopback".into(),
        ))
    }
    fn close_loopback(&self, id: u64) {
        panic!("harness not implemented: close_loopback")
    }
    fn ipc_connect(
        &self,
        name: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<u64, HostError> {
        Err(HostError::Failed(
            "harness not implemented: ipc_connect".into(),
        ))
    }
    fn ipc_write(
        &self,
        id: u64,
        bytes: Vec<u8>,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: ipc_write".into(),
        ))
    }
    fn ipc_read(
        &self,
        id: u64,
        max: usize,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, HostError> {
        Err(HostError::Failed(
            "harness not implemented: ipc_read".into(),
        ))
    }
    fn ipc_close(&self, id: u64) {
        panic!("harness not implemented: ipc_close")
    }
    fn run_process(
        &self,
        cmd: ProcessCommand,
        cwd: Option<&Path>,
        stdin: Option<String>,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<ProcessOutput, HostError> {
        self.fixed_writer(cmd, cwd, stdin, cancel, timeout)
    }
    fn run_process_with_options(
        &self,
        cmd: ProcessCommand,
        cwd: Option<&Path>,
        stdin: Option<String>,
        cancel: &CancellationToken,
        timeout: Duration,
        options: Option<ide_plugin::ProcessOptions>,
    ) -> Result<ProcessOutput, HostError> {
        self.fixed_writer(cmd, cwd, stdin, cancel, timeout)
    }
    fn subscribe(&self, kind: EventKind) {
        panic!("harness not implemented: subscribe")
    }
    fn subscribe_paths_with_options(
        &self,
        kind: &str,
        globs: Vec<String>,
        debounce_ms: Option<u32>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: subscribe_paths_with_options".into(),
        ))
    }
    fn project_generation(&self, root: &Path) -> Result<u64, HostError> {
        Err(HostError::Failed(
            "harness not implemented: project_generation".into(),
        ))
    }
    fn unsubscribe(&self, kind: &str) {
        panic!("harness not implemented: unsubscribe")
    }
    fn start_process(
        &self,
        cmd: ProcessCommand,
        cwd: Option<&Path>,
        client: Option<&str>,
    ) -> Result<u64, HostError> {
        Err(HostError::Failed(
            "harness not implemented: start_process".into(),
        ))
    }
    fn start_process_stream(
        &self,
        cmd: ProcessCommand,
        cwd: Option<&Path>,
        client: Option<&str>,
        options: Option<ide_plugin::ProcessOptions>,
    ) -> Result<u64, HostError> {
        Err(HostError::Failed(
            "harness not implemented: start_process_stream".into(),
        ))
    }
    fn poll_process(&self, id: u64, max: usize) -> Result<ProcessChunk, HostError> {
        Err(HostError::Failed(
            "harness not implemented: poll_process".into(),
        ))
    }
    fn write_process(
        &self,
        id: u64,
        text: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: write_process".into(),
        ))
    }
    fn close_process_stdin(&self, id: u64) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: close_process_stdin".into(),
        ))
    }
    fn kill_process(&self, id: u64) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: kill_process".into(),
        ))
    }
    fn release_process(&self, id: u64) {
        panic!("harness not implemented: release_process")
    }
    fn wait_process(
        &self,
        id: u64,
        max: usize,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<ProcessChunk, HostError> {
        Err(HostError::Failed(
            "harness not implemented: wait_process".into(),
        ))
    }
    fn task_begin(
        &self,
        client: Option<&str>,
        title: String,
        cancellable: bool,
        cancel: CancellationToken,
    ) -> u64 {
        self.tasks.fetch_add(1, Ordering::SeqCst) + 1
    }
    fn task_report(&self, id: u64, done: u32, total: Option<u32>, message: Option<String>) {
        {}
    }
    fn task_cancelled(&self, id: u64) -> bool {
        false
    }
    fn task_end(&self, id: u64) {
        {}
    }
    fn refresh_view(&self, view: &str) {
        panic!("harness not implemented: refresh_view")
    }
    fn refresh_project_view(
        &self,
        client: Option<&str>,
        root: Option<&Path>,
        view: &str,
        directory: Option<String>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: refresh_project_view".into(),
        ))
    }
    fn select_in_project_view(
        &self,
        client: &str,
        view: &str,
        path: String,
        focus: bool,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: select_in_project_view".into(),
        ))
    }
    fn post_view_message(
        &self,
        client: Option<&str>,
        view: &str,
        message: String,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: post_view_message".into(),
        ))
    }
    fn open_terminal(
        &self,
        client: Option<&str>,
        title: String,
        program: &str,
        args: Vec<String>,
        cwd: Option<&Path>,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_terminal".into(),
        ))
    }
    fn open_location(
        &self,
        client: Option<&str>,
        path: &Path,
        line: u32,
        column: u32,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_location".into(),
        ))
    }
    fn open_log_tab(
        &self,
        client: &str,
        key: String,
        title: String,
        log: ServiceLog,
    ) -> Result<(), HostError> {
        Err(HostError::Failed(
            "harness not implemented: open_log_tab".into(),
        ))
    }
    fn locale(&self) -> String {
        "zh-CN".into()
    }
    fn setting(&self, root: Option<&Path>, key: &str) -> Option<String> {
        match key {
            "includeNavigation" => Some("true".into()),
            "pdfPageNumbers" => {
                (*self.pdf_page_numbers.lock().unwrap()).map(|enabled| enabled.to_string())
            }
            "pngDpi" => Some("\"150\"".into()),
            _ => None,
        }
    }
    fn read_text_file(&self, real: &Path, max: usize) -> Result<String, HostError> {
        Err(HostError::Failed(
            "harness not implemented: read_text_file".into(),
        ))
    }
    fn plugin_dir(&self) -> Result<PathBuf, HostError> {
        Ok(self.root.clone())
    }
    fn install_dir(&self) -> Result<PathBuf, HostError> {
        Ok(self.package.clone())
    }
    fn write_text_file(&self, real: &Path, text: &str) -> Result<(), HostError> {
        self.guard(real)?;
        std::fs::write(real, text).map_err(failed)
    }
    fn write_bytes_file(&self, real: &Path, bytes: &[u8]) -> Result<(), HostError> {
        self.guard(real)?;
        std::fs::write(real, bytes).map_err(failed)
    }
}
