//! Wire-format tests. The Rust client speaks the same JSON as the Node daemon
//! and the web app, so every domain type must keep its camelCase fields and
//! its flat role-tagged messages.

use createcode::model::types::{
    now_ms, AgentMode, AppSettings, Attachment, AttachmentKind, ChatSession, DeployDetection,
    ExtensionFinding, ExtensionInfo, ExtensionRisk, ExtensionSummary, FileDiff, McpOAuth,
    McpServer, McpTool, Message, ModelInfo, Pricing, ToolCall, ToolRunStatus, Usage, WorkspaceInfo,
    WorkspaceRecord,
};
use serde_json::json;

fn call() -> ToolCall {
    ToolCall {
        id: "call-1".into(),
        name: "read_file".into(),
        args: json!({ "path": "src/lib.rs" }),
        thought_signature: Some("sig".into()),
    }
}

#[test]
fn user_messages_are_flat_role_objects() {
    let message = Message::user("hello", 1_700_000_000_000);
    let value = serde_json::to_value(&message).unwrap();
    assert_eq!(value["role"], "user");
    assert_eq!(value["content"], "hello");
    assert_eq!(value["createdAt"], 1_700_000_000_000i64);
    assert!(value.get("data").is_none());
    let back: Message = serde_json::from_value(value).unwrap();
    assert_eq!(back.role(), "user");
}

#[test]
fn tool_messages_keep_call_and_status() {
    let mut message = Message::tool(
        call(),
        ToolRunStatus::Done,
        Some("contents".into()),
        now_ms(),
        2,
    );
    if let Message::Tool { data } = &mut message {
        data.duration_ms = Some(120);
        data.diff = Some(FileDiff {
            added: 3,
            removed: 1,
            line: Some(10),
            column: Some(2),
        });
    }
    let value = serde_json::to_value(&message).unwrap();
    assert_eq!(value["role"], "tool");
    assert_eq!(value["status"], "done");
    assert_eq!(value["call"]["name"], "read_file");
    assert_eq!(value["call"]["thoughtSignature"], "sig");
    assert_eq!(value["durationMs"], 120);
    assert_eq!(value["diff"]["added"], 3);
    let back: Message = serde_json::from_value(value).unwrap();
    match back {
        Message::Tool { data } => {
            assert_eq!(data.status, ToolRunStatus::Done);
            assert_eq!(data.call.args["path"], "src/lib.rs");
            assert_eq!(data.round, 2);
        }
        _ => panic!("expected a tool message"),
    }
}

#[test]
fn chat_sessions_round_trip_with_usage() {
    let mut message = Message::assistant("a1", now_ms(), 1);
    if let Message::Assistant { data } = &mut message {
        data.content = "reply".into();
        data.usage = Some(Usage {
            input: Some(10),
            output: Some(20),
            cost: Some(0.01),
        });
        data.cost = Some(0.01);
        data.model = Some("gpt-5".into());
    }
    let session = ChatSession {
        id: "s1".into(),
        title: "Title".into(),
        messages: vec![Message::user("hi", now_ms()), message],
        provider: Some("openai".into()),
        model: Some("gpt-5".into()),
        mode: Some(AgentMode::Plan),
        workspace: Some("/tmp/project".into()),
        title_source: Some("ai".into()),
        ..ChatSession::default()
    };
    let value = serde_json::to_value(&session).unwrap();
    assert_eq!(value["title"], "Title");
    assert_eq!(value["mode"], "plan");
    assert_eq!(value["titleSource"], "ai");
    assert_eq!(value["messages"][1]["usage"]["output"], 20);
    let back: ChatSession = serde_json::from_value(value).unwrap();
    assert_eq!(back.id, session.id);
    assert_eq!(back.messages.len(), 2);
    assert_eq!(back.mode, Some(AgentMode::Plan));
}

#[test]
fn settings_use_camel_case_and_sanitize() {
    let mut settings = AppSettings::default();
    settings.temperature = 0.3;
    settings.max_tokens = 4096;
    settings.web_search_enabled = false;
    settings.chat_font_size = 15.0;
    let value = serde_json::to_value(&settings).unwrap();
    assert_eq!(value["webSearchEnabled"], false);
    assert_eq!(value["maxTokens"], 4096);
    assert_eq!(value["chatFontSize"], 15.0);
    assert!(value.get("systemPrompt").is_some());
    assert!(value.get("web_search_enabled").is_none());

    let back: AppSettings = serde_json::from_value(value).unwrap();
    assert_eq!(back.max_tokens, 4096);
    let repaired = back.sanitize();
    assert_eq!(repaired.provider, settings.provider);
    assert!(repaired.temperature <= 2.0);
    assert!(repaired.max_tokens >= 256);
}

#[test]
fn mcp_servers_keep_transports_tools_and_oauth() {
    let server = McpServer {
        id: "fs".into(),
        name: "Filesystem".into(),
        transport: "stdio".into(),
        enabled: true,
        status: "needs_auth".into(),
        reconnecting: true,
        disabled_tools: vec!["write".into()],
        tools: vec![McpTool {
            name: "read".into(),
            description: "Read".into(),
            input_schema: json!({ "type": "object" }),
            read_only: true,
            ..McpTool::default()
        }],
        oauth: Some(McpOAuth {
            enabled: true,
            client_id: "client".into(),
            authorized: true,
            ..McpOAuth::default()
        }),
        ..McpServer::default()
    };
    let value = serde_json::to_value(&server).unwrap();
    assert_eq!(value["disabledTools"][0], "write");
    assert_eq!(value["tools"][0]["readOnly"], true);
    assert_eq!(value["tools"][0]["inputSchema"]["type"], "object");
    assert_eq!(value["oauth"]["clientId"], "client");
    assert_eq!(value["oauth"]["authorized"], true);
    let back: McpServer = serde_json::from_value(value).unwrap();
    // `needs_auth` is not connected, but a reconnect already carrying tools is
    // still usable so the UI can keep showing them.
    assert!(back.is_usable());
    assert_eq!(back.tools.len(), 1);
}

#[test]
fn usable_mcp_servers_need_a_connection_or_live_reconnect() {
    let mut server = McpServer {
        enabled: true,
        status: "connected".into(),
        ..McpServer::default()
    };
    assert!(server.is_usable());
    server.status = "reconnecting".into();
    assert!(!server.is_usable());
    server.tools.push(McpTool::default());
    assert!(!server.is_usable());
    server.reconnecting = true;
    assert!(server.is_usable());
    server.enabled = false;
    assert!(!server.is_usable());
}

#[test]
fn extension_metadata_round_trips() {
    let extension = ExtensionInfo {
        id: "demo".into(),
        name: "Demo".into(),
        version: "1.2.3".into(),
        author: "you".into(),
        enabled: true,
        trust: "trusted".into(),
        summary: Some(ExtensionSummary {
            renderer: true,
            server: true,
            styles: 2,
            themes: 1,
            web_patches: 1,
            server_patches: 1,
        }),
        risk: ExtensionRisk {
            level: "medium".into(),
            findings: vec![ExtensionFinding {
                id: "f1".into(),
                level: "medium".into(),
                message: "patches the app".into(),
                file: "extension.json".into(),
                ..ExtensionFinding::default()
            }],
        },
        ..ExtensionInfo::default()
    };
    let value = serde_json::to_value(&extension).unwrap();
    assert_eq!(value["summary"]["webPatches"], 1);
    assert_eq!(value["summary"]["serverPatches"], 1);
    assert_eq!(value["risk"]["findings"][0]["message"], "patches the app");
    let back: ExtensionInfo = serde_json::from_value(value).unwrap();
    assert!(back.is_trusted());
    assert_eq!(back.risk_level(), "medium");
    assert_eq!(back.summary.unwrap().styles, 2);
}

#[test]
fn workspace_records_and_state_round_trip() {
    let workspace = WorkspaceInfo {
        root: "/home/you/project".into(),
        name: "project".into(),
        available: true,
        workspaces: vec![WorkspaceRecord {
            path: "/home/you/project".into(),
            name: "project".into(),
            last_opened: 42,
        }],
        ..WorkspaceInfo::default()
    };
    let value = serde_json::to_value(&workspace).unwrap();
    assert_eq!(value["workspaces"][0]["lastOpened"], 42);
    assert_eq!(value["available"], true);
    let back: WorkspaceInfo = serde_json::from_value(value).unwrap();
    assert_eq!(back.workspaces[0].name, "project");
}

#[test]
fn deploy_detection_uses_daemon_field_names() {
    let detection = DeployDetection {
        path: "/tmp/site".into(),
        name: "site".into(),
        framework: "vite".into(),
        package_manager: "pnpm".into(),
        has_node_modules: true,
        build_command: "pnpm build".into(),
        output_dir: "dist".into(),
        expected_output_dir: "dist".into(),
        built: true,
    };
    let value = serde_json::to_value(&detection).unwrap();
    assert_eq!(value["packageManager"], "pnpm");
    assert_eq!(value["hasNodeModules"], true);
    assert_eq!(value["buildCommand"], "pnpm build");
    assert_eq!(value["outputDir"], "dist");
    assert_eq!(value["expectedOutputDir"], "dist");
    let back: DeployDetection = serde_json::from_value(value).unwrap();
    assert!(back.built);
}

#[test]
fn attachments_and_enums_use_lowercase_tags() {
    let attachment = Attachment {
        id: "a1".into(),
        name: "shot.png".into(),
        kind: AttachmentKind::Image,
        mime: "image/png".into(),
        data_url: Some("data:image/png;base64,AAAA".into()),
        ..Attachment::default()
    };
    let value = serde_json::to_value(&attachment).unwrap();
    assert_eq!(value["dataUrl"], "data:image/png;base64,AAAA");
    assert_eq!(value["kind"], "image");
    assert_eq!(
        serde_json::to_value(AgentMode::Build).unwrap(),
        json!("build")
    );
    assert_eq!(
        serde_json::to_value(ToolRunStatus::Awaiting).unwrap(),
        json!("awaiting")
    );
}

#[test]
fn model_pricing_round_trips() {
    let model = ModelInfo {
        id: "m".into(),
        pricing: Some(Pricing {
            input: 1.25,
            output: 5.0,
        }),
        ..ModelInfo::default()
    };
    let value = serde_json::to_value(&model).unwrap();
    assert_eq!(value["pricing"]["input"], 1.25);
    let back: ModelInfo = serde_json::from_value(value).unwrap();
    assert_eq!(back.pricing.unwrap().output, 5.0);
}
