use super::*;

#[test]
fn remote_multiple_known_slash_commands_use_the_local_command_boundary() {
    let mut app = create_test_app();
    app.is_remote = true;
    app.runtime_mode = crate::tui::app::AppRuntimeMode::RemoteClient;

    let rt = tokio::runtime::Runtime::new().expect("runtime");
    let _guard = rt.enter();
    let mut remote = crate::tui::backend::RemoteConnection::dummy();

    rt.block_on(crate::tui::app::remote::submit_remote_slash_input(
        &mut app,
        &mut remote,
        crate::tui::app::input::PreparedInput {
            raw_input: "/help compact /test help".to_string(),
            expanded: "/help compact /test help".to_string(),
            images: vec![],
        },
    ))
    .expect("known built-in slash commands should stay local");

    let messages = app.display_messages();
    assert_eq!(messages.len(), 2);
    assert!(messages[0].content.contains("/compact"));
    assert!(messages[1].content.contains("Usage: /test"));
    assert!(!app.pending_turn);
    assert!(!app.is_processing);
}

#[test]
fn remote_submit_input_never_strands_a_local_pending_turn() {
    // Safety net: any path that reaches `App::submit_input` while attached to a
    // remote session must queue for the remote tick loop rather than set
    // `pending_turn`, which only the local run loop consumes.
    let mut app = create_test_app();
    app.is_remote = true;
    app.runtime_mode = crate::tui::app::AppRuntimeMode::RemoteClient;
    app.input = "plain prompt".to_string();
    app.cursor_pos = app.input.len();

    app.submit_input();

    assert!(
        !app.pending_turn,
        "remote submit_input must not set the local-only pending_turn flag"
    );
    assert_eq!(
        app.queued_messages,
        vec!["plain prompt".to_string()],
        "the prompt should be queued for the remote tick loop"
    );
}

#[test]
fn remote_improve_on_a_session_the_daemon_has_not_saved_yet_does_not_fail() {
    // The daemon writes a new session's file only after its first turn, so
    // `/improve` as the first input must not require that file to exist.
    let _guard = crate::storage::lock_test_env();
    let mut app = create_test_app();
    app.is_remote = true;
    app.runtime_mode = crate::tui::app::AppRuntimeMode::RemoteClient;
    let session_id = "session_unsaved_improve_first_input".to_string();
    app.remote_session_id = Some(session_id.clone());
    assert!(!crate::session::session_exists(&session_id));

    let rt = tokio::runtime::Runtime::new().expect("runtime");
    let _rt_guard = rt.enter();
    let mut remote = crate::tui::backend::RemoteConnection::dummy();

    rt.block_on(
        crate::tui::app::remote::key_handling::submit_prepared_remote_enter_input(
            &mut app,
            &mut remote,
            crate::tui::app::input::PreparedInput {
                raw_input: "/improve".to_string(),
                expanded: "/improve".to_string(),
                images: vec![],
            },
        ),
    )
    .expect("/improve on an unsaved remote session must not error out of the TUI");

    assert_eq!(
        app.improve_mode,
        Some(crate::tui::app::ImproveMode::ImproveRun)
    );
    assert_eq!(
        app.session.improve_mode,
        Some(crate::session::SessionImproveMode::ImproveRun)
    );
    assert!(
        !crate::session::session_exists(&session_id),
        "the client must not create the daemon-owned session file"
    );
}
