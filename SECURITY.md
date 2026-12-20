# Security Policy

## Supported versions

Security fixes are provided for the latest released `0.1.x` version.

## Reporting a vulnerability

Please use the repository's **Security → Report a vulnerability** private advisory flow. Do not open a public Issue containing credentials, personal data, or working exploit details.

Include the affected version, macOS architecture, reproduction steps, and impact. Revoke any API key or token that may have been exposed before sending a report.

## Secret handling

- LLM API keys and the loopback MCP Bearer Token are stored through macOS Keychain, never in SQLite or exports.
- The MCP HTTP server binds only to `127.0.0.1` and requires a constant-time-checked Bearer Token.
- Release builds remap local build paths. Public hygiene checks run in CI.
