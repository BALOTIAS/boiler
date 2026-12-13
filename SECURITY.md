# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :---: |
| `0.1.x` | Yes |

## Reporting a Vulnerability

Please **do not** open public GitHub issues for security vulnerabilities (for example: safety-rail bypasses, MCP/bridge auth issues, archive path traversal, or toolchain integrity bugs).

Report vulnerabilities privately via [GitHub Security Advisories](https://github.com/BALOTIAS/boiler/security/advisories/new). Include steps to reproduce, the affected version (`boiler --version`), and any relevant platform details. We aim to acknowledge reports within 48 hours and coordinate a fix before public disclosure.

## Script Execution Safety Rails

When running unreviewed or model-generated scripts, Boiler provides three flags (`read_only`, `dry_run`, `no_net` on MCP `boiler_run`):

- `--read-only` — the script cannot write to disk or run shell helpers.
- `--dry-run` — file writes through Boiler helpers print unified diffs instead of modifying disk; any other write is blocked.
- `--no-net` — the script cannot open network connections, including loopback and DNS.

How they are enforced depends on the platform:

- **macOS:** the compiled script runs under the OS sandbox (Seatbelt, via `sandbox-exec`). The limits apply to the script and to every process it starts, whatever the source looks like. The profile denies file writes (except under `/dev`) for `--read-only` and `--dry-run` and every socket for `--no-net`, closes the routes to unsandboxed helpers (Mach services, Apple events, launchd jobs), and blocks injecting input into the terminal (TIOCSTI).
- **Linux:** Boiler re-executes itself as an internal wrapper that restricts its own process and then execs the compiled script, so the limits apply to the script and every process it starts. Landlock denies creating, writing, deleting, renaming and truncating files everywhere, except a few device files (`/dev/null`, `/dev/zero`, `/dev/full`, `/dev/tty`, ptys). A seccomp filter denies what Landlock does not cover: metadata changes (chmod, chown, timestamps, extended attributes, inode flags), Unix-domain sockets under `--read-only` and `--dry-run` (so the script cannot ask a local daemon such as Docker or the systemd user bus to write for it), every socket under `--no-net` (loopback and DNS included), io_uring, and injecting input into the terminal. This needs Landlock, that is Linux 5.13 or newer with Landlock enabled. If the restrictions cannot be applied (old kernel, or an outer container that blocks them) the script does not run: Boiler prints `cannot enforce --read-only/--dry-run/--no-net here: <cause>` and exits 126.
- **Windows:** there is no OS sandbox. The rails are a scan of the script's source for write, process, and network calls, plus checks inside Boiler's own helpers. Code that reaches the same APIs another way (an aliased import, a bundled crate that opens files) is not stopped. Do not rely on the rails for untrusted code on Windows.

Setting `BOILER_RAILS=static` in Boiler's environment turns OS enforcement off on every platform and falls back to the source scan plus helper checks.

Limits that hold on macOS and Linux:

- `--read-only` and `--dry-run` do not restrict the network, loopback included, so a local or remote service could still change things on the script's behalf. Add `--no-net` when that matters.
- `--no-net` alone does not restrict file writes.
- Other effects are not restricted, for example sending signals to your other processes, other local IPC, or printing text to your other terminals. The rails are a filesystem-write and network boundary, not a hardened jail.
- Files the caller already opened for the script (for example stdout redirected to a file) stay writable.

The rails cover Rust scripts only. Combining them with `--py` (or `lang: "python"`) is refused, because Python runs outside them. `boiler plate` runs take no rails.

Always review third-party plates and scripts (`boiler plate show <name>`) before running them without safety flags.

## Workspace Trust

A repository controls the files in its own workspace: plates in `.boiler/plates/` and `.boiler_cache/tools/` (a repository can commit `.boiler_cache/` too) upstream server definitions in `.boiler/upstreams.json`, and packs in `.boiler/packs/`. Boiler uses them only in a workspace you trusted with `boiler trust` (`boiler trust --revoke` removes it). Until then, `boiler mcp` does not list the workspace's plates as `boiler_user_<name>` tools (each plate's description would become a tool description), `boiler_info` leaves them out, a prebuilt plate binary in `.boiler_cache/tools/` does not run, project upstream servers do not start, and project packs are not built or loaded (building one runs the crates and build scripts it names). Neither can shadow your global upstream or pack of the same name. Trusted workspace roots are kept one per line in `trusted_workspaces` beside your global plates directory, outside every workspace. Boiler also trusts a workspace when it writes the first plate, upstream or pack into one that has none, since nothing from anyone else is there yet. Trust covers the workspace, not its current files: plates, upstreams and packs that arrive later, for example with a `git pull`, are used too. Global plates, upstreams and packs are yours and work as before, trusted or not. Running a plate by name from its source (`boiler plate run`, `boiler_plate` run) is not gated: it is the same as running any script from the repository.

Compiled scripts, plates and packs are cached in `.boiler_cache/` inside the workspace. Their names include a value only your machine has (the change time and inode of the installed prelude library, its creation time on Windows), so a repository that commits `.boiler_cache/` cannot get a prebuilt binary run in place of the source you see.
