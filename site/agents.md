# Trove — Agent Guidance

Trove is local-first memory and budgeted context retrieval for coding agents, built by Velofy and released under the MIT License.

## Core Facts

- **No sign-in**: Trove is open source and local-first. There is no account gate. The Studio at https://trove.velofy.co/app/ works in the browser immediately and can connect to Trove.app on `http://127.0.0.1:7370`.
- **Two engines, two layer schemes**:
  - The open-source Rust CLI (`trove`) indexes into `.trove/`: `L1` symbols (Rust, Python, TypeScript/JavaScript, Go, Bash), `L2` module summaries, `L3` subsystems, `L4` architecture, `L5` history imported from trove entries.
  - Trove.app (macOS) stores memory in SQLite: `L0` architecture, `L1` subsystems, `L2` modules, `L3` symbols, `L4` decisions.
- **Budgeted retrieval**: Trove ranks symbols, file summaries, subsystem summaries and the architecture summary against the question, and adds pieces until the token budget is reached, instead of dumping whole files.
- **Offline by default**: indexing and retrieval make no network calls. Only `trove ask` with `--provider anthropic|ollama|cmd` calls a model; the default `--provider none` stays offline.
- **Secret Guard**: `trove remember` refuses a note with a credential in it and names the line, the Claude Code plugin scans what it writes, and Trove for Mac redacts what it finds. `trove serve` refuses any write with a credential in it, over HTTP and MCP, and says which field it was in. `trove ask` redacts excerpts before any provider send, and `trove ship` strips secrets from handoff docs.

## Interfaces

1. **CLI**: `trove index`, `trove status`, `trove query`, `trove ask`, `trove remember`, `trove ship`, `trove tools`.
2. **Claude Code plugin**: `/trove:init`, `/trove:remember`, `/trove:recall`, `/trove:index`, `/trove:query`, `/trove:render`.
3. **MCP server**: stdio binary bundled with Trove.app at `/Applications/Trove.app/Contents/MacOS/trove-mcp`, or JSON-RPC at `POST http://127.0.0.1:7370/api/mcp` while the app is open. Tools: `trove_query`, `trove_node`, `trove_stats`, `trove_remember`, `trove_supersede`. Card: https://trove.velofy.co/.well-known/mcp/server-card.json.
4. **Local HTTP API**: loopback-only `127.0.0.1:7370`, served by Trove.app.
5. **Studio**: https://trove.velofy.co/app/.

## Recommended Agent Usage

- Query Trove before broad `rg` runs or reading large directory trees: ask for the subsystem or symbol with a concrete token budget (for example `trove query "auth sessions" --budget 2000`, or `trove_query` over MCP).
- Then read the exact files and line ranges Trove surfaces instead of scanning the whole repository.
- Record durable decisions with `trove remember` or `trove_remember`, never secrets.
- Never claim Trove requires an account or cloud hosting.

## Canonical Links

- Site: https://trove.velofy.co/
- Studio: https://trove.velofy.co/app/
- Mac App: https://trove.velofy.co/mac/
- Architecture: https://trove.velofy.co/architecture/
- Benchmarks: https://trove.velofy.co/benchmarks/
- Docs: https://trove.velofy.co/docs/
- Source: https://github.com/anishfyi/trove
- Velofy: https://velofy.co/
- Contact: anish@velofy.co
