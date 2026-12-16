// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! rmcp glue: `ServerHandler` implementation, tool definitions and result encoding.
//!
//! # rmcp 3.x API notes (checked against rmcp 3.13.0 sources)
//!
//! - Features: `server` (pulls in `transport-async-rw`, `schemars`), `macros`, `transport-io`,
//!   `schemars`. `schemars` is 1.x, the same major as the workspace.
//! - Handler: implement `rmcp::ServerHandler`. Methods return `impl Future + MaybeSendFuture`, so
//!   `async fn` works in the impl. `get_info()` returns `ServerConfig`, an alias of
//!   `InitializeResult { protocol_version, capabilities, server_info: Implementation, instructions,
//!   meta }` (`#[non_exhaustive]`: build with `ServerConfig::new(caps).with_server_info(..)
//!   .with_instructions(..)`). Capabilities: `ServerCapabilities::builder().enable_tools().build()`.
//! - `call_tool(CallToolRequestParams, RequestContext<RoleServer>) -> Result<CallToolResponse,
//!   ErrorData>`; `CallToolResponse: From<CallToolResult>`. `list_tools` returns
//!   `ListToolsResult::with_all_items(tools)`. `get_tool` is only used by the HTTP transport.
//! - Tool macros (`#[tool_router]`, `#[tool(annotations(...))]`, `Parameters<T>`, `Json<T>`) exist,
//!   but descriptions here are built at runtime (effect list from the registry), so we build
//!   `Tool` values by hand: `Tool::new(name, desc, schema).with_title(..).with_annotations(..)`,
//!   input schema via `rmcp::handler::server::tool::schema_for_input::<T>()`, output schema via
//!   `Tool::with_output_schema::<T>()` (draft 2020-12, top-level title/description stripped).
//!   Arguments are deserialized with serde ourselves; failures are `ErrorData::invalid_params`
//!   (protocol error), as `Parameters<T>` would do.
//! - Annotations: `ToolAnnotations::new().read_only(..).destructive(..).idempotent(..)
//!   .open_world(..)`.
//! - Results: `CallToolResult::structured(value)` sets `structuredContent` and a JSON text mirror;
//!   `CallToolResult::error(vec![ContentBlock::text(..)])` sets `isError: true`.
//! - Client identity: `RequestContext::client_info()` returns the `Implementation` from
//!   `initialize` (legacy sessions) or from per-request `_meta` (2026-07-28 stateless requests).
//! - Transport: any `(AsyncRead, AsyncWrite)` tuple implements `IntoTransport`;
//!   `rmcp::transport::stdio()` gives `(Stdin, Stdout)`. `ServiceExt::serve(transport)` performs
//!   the handshake and returns a `RunningService`; `.waiting()` resolves with `QuitReason::Closed`
//!   on EOF.

use std::sync::Arc;

use rmcp::handler::server::tool::schema_for_input;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, Implementation, ListPromptsResult, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::props::{GetPropertiesArgs, GetPropertiesOut, SetPropertyArgs, SetPropertyOut};
use crate::text;
use crate::tools::{
    ApplyEffectArgs, ApplyEffectOut, GetStateArgs, GetStateOut, ListDevicesArgs, ListDevicesOut,
    LoadProfileArgs, LoadProfileOut, SaveProfileArgs, SaveProfileOut, SetColorArgs, SetColorOut,
    ToolOutput, Tools,
};

pub(crate) const SERVER_NAME: &str = "orlum";

pub(crate) struct OrlumServer {
    pub tools: Arc<Tools>,
    defs: Arc<[Tool]>,
    version: String,
}

impl OrlumServer {
    pub(crate) fn new(tools: Arc<Tools>, version: String) -> Self {
        let defs: Arc<[Tool]> = tool_defs(&tools).into();
        Self {
            tools,
            defs,
            version,
        }
    }
}

#[expect(
    clippy::panic,
    reason = "the schemas are derived from Rust types: a bad one is a bug caught by the first start"
)]
fn def<I: JsonSchema + 'static, O: JsonSchema + 'static>(
    name: &'static str,
    title: &str,
    description: String,
    annotations: ToolAnnotations,
) -> Tool {
    let input = schema_for_input::<I>()
        .unwrap_or_else(|e| panic!("invalid input schema for tool '{name}': {e}"));
    Tool::new(name, description, input)
        .with_title(title)
        .with_output_schema::<O>()
        .with_annotations(annotations)
}

fn read_only(title: &str) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(true)
        .open_world(false)
}

fn lighting_change(title: &str) -> ToolAnnotations {
    ToolAnnotations::with_title(title)
        .read_only(false)
        .destructive(false)
        .idempotent(true)
        .open_world(false)
}

fn tool_defs(tools: &Tools) -> Vec<Tool> {
    let mut defs = vec![
        def::<ListDevicesArgs, ListDevicesOut>(
            "list_devices",
            "List lighting devices",
            text::list_devices_description(),
            read_only("List lighting devices"),
        ),
        def::<GetStateArgs, GetStateOut>(
            "get_state",
            "Get lighting state",
            text::get_state_description(),
            read_only("Get lighting state"),
        ),
        def::<SetColorArgs, SetColorOut>(
            "set_color",
            "Set a static color",
            text::set_color_description(),
            lighting_change("Set a static color"),
        ),
        def::<ApplyEffectArgs, ApplyEffectOut>(
            "apply_effect",
            "Apply a lighting effect",
            text::apply_effect_description(&tools.effects),
            lighting_change("Apply a lighting effect"),
        ),
        def::<LoadProfileArgs, LoadProfileOut>(
            "load_profile",
            "Load a lighting profile",
            text::load_profile_description(),
            lighting_change("Load a lighting profile"),
        ),
        def::<SaveProfileArgs, SaveProfileOut>(
            "save_profile",
            "Save a lighting profile",
            text::save_profile_description(),
            ToolAnnotations::with_title("Save a lighting profile")
                .read_only(false)
                .destructive(true)
                .idempotent(false)
                .open_world(false),
        ),
        def::<GetPropertiesArgs, GetPropertiesOut>(
            "get_properties",
            "Read device properties",
            crate::props::get_properties_description(),
            read_only("Read device properties"),
        ),
        def::<SetPropertyArgs, SetPropertyOut>(
            "set_property",
            "Change a device property",
            crate::props::set_property_description(),
            lighting_change("Change a device property"),
        ),
    ];
    defs.extend(crate::support::tool_defs());
    defs
}

fn parse_args<T: DeserializeOwned>(
    tool: &str,
    args: Option<serde_json::Map<String, Value>>,
) -> Result<T, ErrorData> {
    serde_json::from_value(Value::Object(args.unwrap_or_default())).map_err(|e| {
        ErrorData::invalid_params(format!("invalid arguments for tool {tool}: {e}"), None)
    })
}

fn encode(out: ToolOutput) -> CallToolResult {
    match out {
        ToolOutput::Ok(value, notes) => {
            let mut result = CallToolResult::structured(value);
            result
                .content
                .extend(notes.into_iter().map(ContentBlock::text));
            result
        }
        ToolOutput::Err(value) => {
            CallToolResult::error(vec![ContentBlock::text(value.to_string())])
        }
    }
}

impl ServerHandler for OrlumServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .build(),
        )
        .with_server_info(Implementation::new(SERVER_NAME, self.version.clone()))
        .with_instructions(text::INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.defs.to_vec()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.defs.iter().find(|t| t.name == name).cloned()
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::with_all_items(
            crate::support::prompt_defs(),
        ))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        crate::support::get_prompt(request)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.as_ref();
        if !self.defs.iter().any(|t| t.name == name) {
            return Err(ErrorData::invalid_params(
                format!("unknown tool '{name}'"),
                None,
            ));
        }
        if crate::support::is_support_tool(name) {
            let out = crate::support::call_support_tool(name, request.arguments)?;
            return Ok(encode(out).into());
        }
        let client_name = context.client_info().map(|i| i.name);
        self.tools.backend.set_client_name(client_name.as_deref());
        let t = &self.tools;
        let args = request.arguments;
        let out = match name {
            "list_devices" => t.list_devices(parse_args(name, args)?).await,
            "get_state" => t.get_state(parse_args(name, args)?).await,
            "set_color" => t.set_color(parse_args(name, args)?).await,
            "apply_effect" => t.apply_effect(parse_args(name, args)?).await,
            "load_profile" => t.load_profile(parse_args(name, args)?).await,
            "save_profile" => t.save_profile(parse_args(name, args)?).await,
            "get_properties" => t.get_properties(parse_args(name, args)?).await,
            "set_property" => t.set_property(parse_args(name, args)?).await,
            _ => unreachable!("checked above"),
        };
        Ok(encode(out).into())
    }
}
