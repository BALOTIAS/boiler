# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :---: |
| `0.1.x` | Yes |

## Reporting a Vulnerability

Please **do not** open public GitHub issues for security vulnerabilities (for example: safety-rail bypasses, MCP/bridge auth issues, archive path traversal, or toolchain integrity bugs).

Report vulnerabilities privately via [GitHub Security Advisories](https://github.com/BALOTIAS/boiler/security/advisories/new). Include steps to reproduce, the affected version (`boiler --version`), and any relevant platform details. We aim to acknowledge reports within 48 hours and coordinate a fix before public disclosure.

## Script Execution Safety Rails

When running unreviewed or model-generated scripts, Boiler provides defense-in-depth flags:

- `--read-only` — blocks mutating filesystem helpers (`write`, `write_text`, `store`, etc.) and command execution helpers (`sh`, `cmd`, etc.).
- `--dry-run` — intercepts file writes and prints unified diffs instead of modifying disk.
- `--no-net` — disables HTTP, DNS, port checks, and upstream network helpers.

Always review third-party plates and scripts (`boiler plate show <name>`) before running them without safety flags.
