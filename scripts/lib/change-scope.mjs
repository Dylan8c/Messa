// Which checks a set of changed files needs. Anything not listed here counts as
// application code, so a new path is always checked in full until it is added.

/** Documentation and text that nothing builds. */
const DOCS = /^(docs\/.*\.(md|webp|png|jpg|svg)|[^/]+\.md|LICENSE|\.github\/ISSUE_TEMPLATE\/.*\.md|\.github\/pull_request_template\.md)$/;

/**
 * - `code`: something may affect the application; run everything.
 * - `docs`: documentation only.
 */
export function changeScope(files) {
  if (files.length === 0) return { scope: "code" };
  if (files.every((file) => DOCS.test(file))) return { scope: "docs" };
  return { scope: "code" };
}

/**
 * Paths that change how the desktop builds and tests: dependencies, the
 * toolchain, build settings and the CI itself. A pull request touching one runs
 * the full Rust suite on every platform instead of only on the primary runner.
 * Ordinary code in `desktop/` or the build scripts is not listed: clippy
 * compiles it on every platform anyway, and the tests run there after merging.
 */
const PLATFORM =
  /^(Cargo\.lock|rust-toolchain\.toml|package\.json|\.config\/nextest\.toml|\.github\/workflows\/ci\.yml)$|^(\.cargo\/|scripts\/mcp-sidecar)/;

/** Conditional compilation on the operating system: `cfg(windows)`, `cfg!(target_os = "macos")`, ... */
const PLATFORM_CFG = /\bcfg!?\s*\([^)]*\b(windows|unix|target_os|target_family|target_arch|target_env)\b/;

/** Generated TypeScript bindings emitted from Rust types (`bun run types:generate`). */
const FRONTEND_GENERATED = /^frontend\/src\/generated\//;

/** Frontend fixture files directly embedded into `messa-core` via `include_str!`. */
const FRONTEND_RUST_EMBEDDED = /^frontend\/src\/features\/mail\/__fixtures__\/mailto-vectors\.json$/;

/** Backend/host-only code paths that cannot affect the `frontend/` UI check suite. */
const NON_FRONTEND_CODE =
  /^(core\/|host-rpc\/|desktop\/|mcp-server\/|mcp-bridge\/|Cargo\.toml$|Cargo\.lock$|rust-toolchain\.toml$|\.cargo\/|\.config\/nextest\.toml$)/;

/** Workspace-wide Rust inputs whose changes require running the full `--workspace` suite. */
const WORKSPACE_RUST_INPUT =
  /^(core\/|frontend\/src\/features\/mail\/__fixtures__\/mailto-vectors\.json$|locales\/[^/]+\/(notifications|composeTemplates)\.json$|Cargo\.toml$|Cargo\.lock$|rust-toolchain\.toml$|\.cargo\/|\.config\/nextest\.toml$|\.github\/workflows\/ci\.yml$|package\.json$)/;

/** Shared desktop/MCP icon assets consumed by both `messa-desktop` and `messa-mcp-bridge`. */
const MCP_BRIDGE_ICON_INPUT = /^(desktop\/icons\/mcp\/|branding\/)/;

const DESKTOP_RUST_INPUT =
  /^(desktop\/|branding\/|locales\/[^/]+\/desktop\.json$|scripts\/(mcp-sidecar|test-windows-touchpad|macos-dev-|check-macos-sdk|check-windows-binaries|updater-manifest|build-windows-portable))/;

const NON_RUST_KNOWN_CODE = /^(frontend\/src\/generated\/|locales\/|bun\.lock$|scripts\/|\.github\/)/;

/** Canonical workspace crate order for deterministic CLI/CI output. */
const WORKSPACE_PACKAGES = [
  "messa-core",
  "messa-host-rpc",
  "messa-desktop",
  "messa-mcp-server",
  "messa-mcp-bridge",
];

function isNonCode(file) {
  return DOCS.test(file);
}

function isPureFrontend(file) {
  return file.startsWith("frontend/") && !FRONTEND_GENERATED.test(file) && !FRONTEND_RUST_EMBEDDED.test(file);
}

/**
 * Orthogonal host/target scopes for code changes:
 * - `frontend`: false only when every changed code file is backend/host-only
 *   (repo guardrails still run, and the Rust runner runs `types:check`).
 * - `rust`: false only when every changed code file is purely inside `frontend/`
 *   (excluding `frontend/src/generated/`) or non-code docs files.
 * - `desktopMatrix`: false when every changed file is confined to non-code or
 *   pure `frontend/` files.
 */
export function hostScopes(files) {
  if (files.length === 0) {
    return { frontend: true, rust: true, desktopMatrix: true };
  }
  const codeFiles = files.filter((file) => !isNonCode(file));
  if (codeFiles.length === 0) {
    return { frontend: false, rust: false, desktopMatrix: false };
  }
  const frontend = !codeFiles.every((file) => NON_FRONTEND_CODE.test(file));
  const rust = !codeFiles.every(isPureFrontend);
  const desktopMatrix = !codeFiles.every(isPureFrontend);
  return { frontend, rust, desktopMatrix };
}

/**
 * Narrowed Cargo package list for Rust tests based on the workspace's one-way
 * dependency graph (`core` -> `host-rpc` / `mcp-server` -> host crates).
 *
 * Returns:
 * - `["workspace"]` when any core/workspace-wide or unrecognized code file changed (fail-safe);
 * - `[]` when no Rust crate's tests can be affected;
 * - a canonical ordered list of affected Cargo package names otherwise.
 */
export function rustTestPackages(files) {
  if (files.length === 0) return ["workspace"];
  const relevant = files.filter((file) => !isNonCode(file) && !isPureFrontend(file));
  if (relevant.length === 0) return [];

  const packages = new Set();
  for (const file of relevant) {
    if (WORKSPACE_RUST_INPUT.test(file)) {
      return ["workspace"];
    }
    if (file.startsWith("host-rpc/")) {
      packages.add("messa-host-rpc");
      packages.add("messa-desktop");
    } else if (file.startsWith("mcp-server/")) {
      packages.add("messa-mcp-server");
      packages.add("messa-mcp-bridge");
      packages.add("messa-desktop");
    } else if (file.startsWith("mcp-bridge/") || /^scripts\/mcp-sidecar/.test(file)) {
      packages.add("messa-mcp-bridge");
      packages.add("messa-desktop");
    } else if (MCP_BRIDGE_ICON_INPUT.test(file)) {
      packages.add("messa-mcp-bridge");
      packages.add("messa-desktop");
    } else if (DESKTOP_RUST_INPUT.test(file)) {
      packages.add("messa-desktop");
    } else if (NON_RUST_KNOWN_CODE.test(file)) {
      // Known non-Rust code path (e.g. non-embedded locales, JS scripts, generated TS).
    } else {
      // Unknown code path: fail safe and run the full workspace test suite.
      return ["workspace"];
    }
  }
  return WORKSPACE_PACKAGES.filter((pkg) => packages.has(pkg));
}

/**
 * Whether a change needs the full Rust suite on every platform: a platform path
 * changed, or the changed Rust lines or the lines around them (`diff`, see
 * {@link rustDiff}) branch on the platform. Whole files are not checked: a few
 * files that every feature touches, like the desktop entry point, also hold a
 * platform branch somewhere.
 */
export function platformScope(files, diff) {
  if (files.length === 0 || files.some((file) => PLATFORM.test(file))) return true;
  return PLATFORM_CFG.test(diff);
}

/** Renames are split, so a file moved out of the application still counts as code. */
export function changedFiles(git, range) {
  return git(["diff", "--name-only", "--no-renames", "-z", range]).split("\0").filter(Boolean);
}

/**
 * The changed lines of Rust files with five lines around each change, for
 * {@link platformScope}: enough to see the attribute on an item that changed.
 */
export function rustDiff(git, range) {
  return git(["diff", "--no-renames", "--no-color", "-U5", range, "--", "*.rs"])
    .split("\n")
    .filter((line) => /^[-+ ]/.test(line) && !line.startsWith("---") && !line.startsWith("+++"))
    .join("\n");
}
