use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    FromStoredJsonError, JSONMCPServer, JSONTransportType, MCPServer, TemplatableMCPServer,
    TransportType,
};

#[test]
fn cli_json_preserves_environment_and_working_directory() {
    let server: JSONMCPServer = serde_json::from_value(json!({
        "command": "node",
        "args": ["server.js"],
        "env": {"TOKEN": "secret"},
        "working_directory": "/repo"
    }))
    .unwrap();

    let JSONTransportType::CLIServer {
        command,
        args,
        env,
        working_directory,
    } = server.transport_type
    else {
        panic!("expected a CLI server");
    };
    assert_eq!(command, "node");
    assert_eq!(args, vec!["server.js".to_owned()]);
    assert_eq!(env.get("TOKEN").map(String::as_str), Some("secret"));
    assert_eq!(working_directory.as_deref(), Some("/repo"));
}

#[test]
fn cli_json_defaults_optional_configuration() {
    let server: JSONMCPServer = serde_json::from_value(json!({"command": "server"})).unwrap();

    assert_eq!(
        serde_json::to_value(server).unwrap(),
        json!({
            "command": "server",
            "args": [],
            "env": {},
            "working_directory": null
        })
    );
}

#[test]
fn http_json_accepts_server_url_alias() {
    let server: JSONMCPServer = serde_json::from_value(json!({
        "serverUrl": "https://example.test/mcp",
        "headers": {"Authorization": "Bearer secret"}
    }))
    .unwrap();

    assert_eq!(
        serde_json::to_value(server).unwrap(),
        json!({
            "url": "https://example.test/mcp",
            "headers": {"Authorization": "Bearer secret"}
        })
    );
}

#[test]
fn http_json_defaults_headers() {
    let server: JSONMCPServer =
        serde_json::from_value(json!({"url": "https://example.test/sse"})).unwrap();

    assert_eq!(
        serde_json::to_value(server).unwrap(),
        json!({"url": "https://example.test/sse", "headers": {}})
    );
}

#[test]
fn cli_transport_omits_secret_values_when_serialized() {
    let transport: TransportType = serde_json::from_value(json!({
        "CLIServer": {
            "command": "server",
            "cwd_parameter": "/repo",
            "static_env_vars": [{"name": "TOKEN", "value": "secret"}]
        }
    }))
    .unwrap();

    let TransportType::CLIServer(server) = &transport else {
        panic!("expected a CLI transport");
    };
    assert_eq!(server.static_env_vars[0].value, "secret");
    let serialized = serde_json::to_value(transport).unwrap();
    assert_eq!(
        serialized,
        json!({
            "CLIServer": {
                "command": "server",
                "args": [],
                "cwd_parameter": "/repo",
                "static_env_vars": [{"name": "TOKEN"}]
            }
        })
    );
    let decoded: TransportType = serde_json::from_value(serialized).unwrap();
    let TransportType::CLIServer(server) = decoded else {
        panic!("expected a CLI transport");
    };
    assert_eq!(server.static_env_vars[0].value, "");
}

#[test]
fn http_transport_omits_secret_values_when_serialized() {
    let transport: TransportType = serde_json::from_value(json!({
        "ServerSentEvents": {
            "url": "https://example.test/mcp",
            "headers": [{"name": "Authorization", "value": "Bearer secret"}]
        }
    }))
    .unwrap();

    let TransportType::ServerSentEvents(server) = &transport else {
        panic!("expected an HTTP transport");
    };
    assert_eq!(server.headers[0].value, "Bearer secret");
    let serialized = serde_json::to_value(transport).unwrap();
    assert_eq!(
        serialized,
        json!({
            "ServerSentEvents": {
                "url": "https://example.test/mcp",
                "headers": [{"name": "Authorization"}]
            }
        })
    );
    let decoded: TransportType = serde_json::from_value(serialized).unwrap();
    let TransportType::ServerSentEvents(server) = decoded else {
        panic!("expected an HTTP transport");
    };
    assert_eq!(server.headers[0].value, "");
}

#[test]
fn local_server_defaults_missing_identity() {
    let server: MCPServer = serde_json::from_value(json!({
        "name": "remote",
        "transport_type": {"ServerSentEvents": {"url": "https://example.test/mcp"}}
    }))
    .unwrap();

    assert_eq!(
        serde_json::to_value(server).unwrap(),
        json!({
            "name": "remote",
            "uuid": "00000000-0000-0000-0000-000000000000",
            "transport_type": {"ServerSentEvents": {
                "url": "https://example.test/mcp", "headers": []
            }}
        })
    );
}

fn assert_wrapped_server(config: Value) {
    let servers = TemplatableMCPServer::find_template_map_strict(&config);

    assert_eq!(servers.len(), 1);
    assert_eq!(servers.get("local"), Some(&json!({"command": "server"})));
    assert_eq!(
        TemplatableMCPServer::find_template_map(config).unwrap(),
        servers
    );
}

#[test]
fn recognizes_claude_desktop_wrapper() {
    assert_wrapped_server(json!({"mcpServers": {"local": {"command": "server"}}}));
}

#[test]
fn recognizes_servers_wrapper() {
    assert_wrapped_server(json!({"servers": {"local": {"command": "server"}}}));
}

#[test]
fn recognizes_nested_mcp_wrapper() {
    assert_wrapped_server(json!({"mcp": {"servers": {"local": {"command": "server"}}}}));
}

#[test]
fn recognizes_snake_case_wrapper() {
    assert_wrapped_server(json!({"mcp_servers": {"local": {"command": "server"}}}));
}

#[test]
fn strict_parsing_rejects_unrelated_bare_settings() {
    let config = json!({"local": {"command": "server"}});

    assert!(TemplatableMCPServer::find_template_map_strict(&config).is_empty());
    assert_eq!(
        TemplatableMCPServer::find_template_map(config)
            .unwrap()
            .get("local"),
        Some(&json!({"command": "server"}))
    );
}

#[test]
fn nested_wrapper_takes_precedence_over_other_wrappers() {
    let config = json!({
        "mcp": {"servers": {}},
        "mcpServers": {"local": {"command": "server"}}
    });

    assert!(TemplatableMCPServer::find_template_map_strict(&config).is_empty());
    assert!(
        TemplatableMCPServer::find_template_map(config)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn user_json_roundtrip_preserves_template_variables_and_raw_secrets() {
    let servers = TemplatableMCPServer::from_user_json(
        r#"
        "local": {
            "command": "{{command}}",
            "description": "Local server",
            "env": {"TOKEN": "secret"},
            "headers": {"Authorization": "Bearer secret"}
        }
    "#,
    )
    .unwrap();

    assert_eq!(servers.len(), 1);
    let server = &servers[0];
    assert_eq!(server.name, "local");
    assert_eq!(server.description.as_deref(), Some("Local server"));
    assert_eq!(server.template.variables.len(), 1);
    assert_eq!(server.template.variables[0].key, "command");
    assert_eq!(server.template.variables[0].allowed_values, None);
    assert_eq!(
        serde_json::from_str::<Value>(&server.to_user_json()).unwrap(),
        json!({
            "local": {
                "command": "{{command}}",
                "description": "Local server",
                "env": {"TOKEN": "secret"},
                "headers": {"Authorization": "Bearer secret"}
            }
        })
    );
}

#[test]
fn stored_json_restores_caller_supplied_identity() {
    let uuid = Uuid::parse_str("d233f3d3-8ba9-4350-aeb1-6d534a430b64").unwrap();
    let server = TemplatableMCPServer::from_stored_json(
        r#"{"mcpServers":{"local":{"command":"server"}}}"#,
        uuid,
    )
    .unwrap();

    assert_eq!(server.uuid, uuid);
    assert_eq!(server.name, "local");
}

#[test]
fn stored_json_rejects_empty_or_multiple_servers() {
    assert!(matches!(
        TemplatableMCPServer::from_stored_json(r#"{"mcpServers":{}}"#, Uuid::nil()),
        Err(FromStoredJsonError::NoServersFound)
    ));
    assert!(matches!(
        TemplatableMCPServer::from_stored_json(
            r#"{"first":{"command":"a"},"second":{"command":"b"}}"#,
            Uuid::nil(),
        ),
        Err(FromStoredJsonError::TooManyServersFound)
    ));
}

#[test]
fn stored_json_reports_malformed_input() {
    assert!(matches!(
        TemplatableMCPServer::from_stored_json("not json", Uuid::nil()),
        Err(FromStoredJsonError::ParseError(_))
    ));
}

#[test]
fn legacy_template_json_ignores_gallery_metadata() {
    let server: TemplatableMCPServer = serde_json::from_value(json!({
        "uuid": "00000000-0000-0000-0000-000000000000",
        "name": "local",
        "template": {"json": "{}", "variables": [{"key": "command"}]},
        "gallery_data": {"gallery_item_id": "00000000-0000-0000-0000-000000000001", "version": 2}
    }))
    .unwrap();

    assert_eq!(server.version, 0);
    assert_eq!(server.template.variables[0].allowed_values, None);
    assert_eq!(
        serde_json::to_value(server).unwrap(),
        json!({
            "uuid": "00000000-0000-0000-0000-000000000000",
            "name": "local",
            "description": null,
            "template": {"json": "{}", "variables": [{"key": "command", "allowed_values": null}]},
            "version": 0
        })
    );
}
