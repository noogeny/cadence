use remote_server::auth::RemoteServerAuthContext;

/// Builds the auth context for remote-server connections. Cadence has no user accounts, so
/// connections never carry a bearer token and are keyed by the local anonymous id.
pub fn local_auth_context(anonymous_id: String) -> RemoteServerAuthContext {
    RemoteServerAuthContext::new(
        || Box::pin(async { None }),
        move || anonymous_id.clone(),
        String::new(),
        String::new(),
    )
}
