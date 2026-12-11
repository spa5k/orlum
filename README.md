# lightsmith

Open-source RGB lighting control, written in Rust.

- **One core, native UIs.** There's one daemon that owns your hardware, with
  native apps on top: WinUI 3 on Windows, SwiftUI on macOS, GTK4 on Linux.
- **Agent-controllable.** Everything can be driven from a JSON CLI, and AI
  agents can use the built-in MCP server (`lightsmith mcp`).
- **Interoperable.** Optionally speaks the OpenRGB SDK protocol, so existing
  tools can drive Lightsmith, and it can import devices from a running OpenRGB server.

> Status: **planning**. See [docs/PLAN.md](docs/PLAN.md).

## License

GPL-2.0-or-later.
