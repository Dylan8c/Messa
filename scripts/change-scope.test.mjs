import { afterAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { changeScope, hostScopes, platformScope, rustTestPackages } from "./lib/change-scope.mjs";
import { gitIn } from "./lib/release-pr.mjs";

describe("changeScope", () => {
  const cases = [
    [["README.md", "docs/architecture/overview.md"], "docs"],
    [["CHANGELOG.md"], "docs"],
    [["frontend/src/App.tsx"], "code"],
    [["core/src/lib.rs"], "code"],
    [["scripts/check-change-scope.mjs"], "code"],
    [[".github/workflows/ci.yml"], "code"],
    [["docs/extra/a.ts"], "code"],
    [["core/docs/a.rs"], "code"],
    [[], "code"],
  ];
  for (const [files, scope] of cases) {
    test(files.join(", ") || "no files", () => expect(changeScope(files)).toEqual({ scope }));
  }
});

describe("platformScope", () => {
  const cases = [
    ["core logic", ["core/src/mail/render.rs"], "+let a = 1;", false],
    ["frontend only", ["frontend/src/App.tsx"], "", false],
    ["desktop code without platform branches", ["desktop/src/main.rs"], "+commands::emails_move,", false],
    ["the desktop command list", ["desktop/build.rs"], '+"emails_move",', false],
    ["a crate manifest", ["desktop/Cargo.toml"], "", false],
    ["dependencies", ["Cargo.lock"], "", true],
    ["toolchain", ["rust-toolchain.toml"], "", true],
    ["build settings", [".cargo/config.toml"], "", true],
    ["nextest settings", [".config/nextest.toml"], "", true],
    ["CI workflow", [".github/workflows/ci.yml"], "", true],
    ["scripts", ["package.json"], "", true],
    ["the MCP sidecar script", ["scripts/mcp-sidecar.mjs"], "", true],
    ["a nested package manifest", ["frontend/package.json"], "", false],
    ["an added platform branch", ["core/src/net/a.rs"], "+#[cfg(windows)]\n+fn pipe() {}", true],
    ["a change next to a platform attribute", ["desktop/src/tray.rs"], ' #[cfg(target_os = "macos")]\n-fn a() {}\n+fn b() {}', true],
    ["target_os in cfg!", ["core/src/net/a.rs"], '+if cfg!(target_os = "macos") {}', true],
    ["nested cfg", ["core/src/net/a.rs"], "+#[cfg(all(test, not(unix)))]", true],
    ["a removed platform branch", ["core/src/net/a.rs"], "-#[cfg(unix)]", true],
    ["cfg on something else", ["core/src/net/a.rs"], "+#[cfg(test)]\n+#[cfg_attr(test, derive(Debug))]", false],
    ["no files", [], "", true],
  ];
  for (const [name, files, diff, platform] of cases) {
    test(name, () => expect(platformScope(files, diff)).toBe(platform));
  }
});

describe("hostScopes", () => {
  const cases = [
    ["frontend-only", ["frontend/src/App.tsx"], { frontend: true, rust: false, desktopMatrix: false }],
    [
      "frontend plus docs",
      ["frontend/src/features/mail/view.tsx", "docs/architecture/ui-design.md"],
      { frontend: true, rust: false, desktopMatrix: false },
    ],
    [
      "shared core-rpc-client",
      ["frontend/src/lib/core-rpc-client.ts"],
      { frontend: true, rust: false, desktopMatrix: false },
    ],
    [
      "frontend/src/generated",
      ["frontend/src/generated/accounts.ts"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "locales",
      ["locales/en/notifications.json"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "branding",
      ["branding/logo.svg"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "desktop-only",
      ["desktop/src/main.rs"],
      { frontend: false, rust: true, desktopMatrix: true },
    ],
    [
      "mcp-server and mcp-bridge",
      ["mcp-server/src/handler.rs", "mcp-bridge/src/main.rs"],
      { frontend: false, rust: true, desktopMatrix: true },
    ],
    [
      "core shared crate",
      ["core/src/lib.rs"],
      { frontend: false, rust: true, desktopMatrix: true },
    ],
    [
      "host-rpc shared crate",
      ["host-rpc/src/accounts.rs"],
      { frontend: false, rust: true, desktopMatrix: true },
    ],
    [
      "CI workflow",
      [".github/workflows/ci.yml"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "Cargo.lock and rust-toolchain.toml",
      ["Cargo.lock", "rust-toolchain.toml"],
      { frontend: false, rust: true, desktopMatrix: true },
    ],
    [
      "package.json",
      ["package.json"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "bun.lock",
      ["bun.lock"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "Cargo.toml",
      ["Cargo.toml"],
      { frontend: false, rust: true, desktopMatrix: true },
    ],
    [
      "non-platform script",
      ["scripts/check-change-scope.mjs"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "unknown root code file",
      ["custom-crate/src/lib.rs"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "mailto shared fixture embedded by messa-core",
      ["frontend/src/features/mail/__fixtures__/mailto-vectors.json"],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
    [
      "docs-only",
      ["README.md", "docs/architecture/overview.md"],
      { frontend: false, rust: false, desktopMatrix: false },
    ],
    [
      "no files (fail-safe)",
      [],
      { frontend: true, rust: true, desktopMatrix: true },
    ],
  ];
  for (const [name, files, expected] of cases) {
    test(name, () => expect(hostScopes(files)).toEqual(expected));
  }
});

describe("rustTestPackages", () => {
  const cases = [
    ["no files (fail-safe)", [], ["workspace"]],
    ["docs-only", ["README.md", "docs/architecture/overview.md"], []],
    ["frontend-only", ["frontend/src/App.tsx"], []],
    ["non-embedded locale", ["locales/en/settings.json"], []],
    ["generated TS", ["frontend/src/generated/accounts.ts"], []],
    ["JS script", ["scripts/check-i18n.mjs"], []],
    ["desktop-only", ["desktop/src/main.rs"], ["messa-desktop"]],
    ["mcp icon asset shared with bridge", ["desktop/icons/mcp/messa-mcp.ico"], ["messa-desktop", "messa-mcp-bridge"]],
    ["branding shared with bridge", ["branding/logo.svg"], ["messa-desktop", "messa-mcp-bridge"]],
    ["mailto fixture embedded by core", ["frontend/src/features/mail/__fixtures__/mailto-vectors.json"], ["workspace"]],
    ["desktop embedded locale", ["locales/zh-CN/desktop.json"], ["messa-desktop"]],
    ["mcp-bridge-only", ["mcp-bridge/src/main.rs"], ["messa-desktop", "messa-mcp-bridge"]],
    ["mcp-server-only", ["mcp-server/src/handler.rs"], ["messa-desktop", "messa-mcp-server", "messa-mcp-bridge"]],
    ["host-rpc-only", ["host-rpc/src/accounts.rs"], ["messa-host-rpc", "messa-desktop"]],
    ["core shared crate", ["core/src/app.rs"], ["workspace"]],
    ["core embedded locale", ["locales/en/notifications.json"], ["workspace"]],
    ["Cargo.lock", ["Cargo.lock"], ["workspace"]],
    ["unknown root code path (fail-safe)", ["custom-crate/src/lib.rs"], ["workspace"]],
  ];
  for (const [name, files, expected] of cases) {
    test(name, () => expect(rustTestPackages(files)).toEqual(expected));
  }
});

describe("check-change-scope", () => {
  const dir = mkdtempSync(join(tmpdir(), "messa-change-scope-test-"));
  afterAll(() => rmSync(dir, { recursive: true, force: true }));
  const git = gitIn(dir);
  const commit = () => {
    git(["add", "-A"]);
    git(["-c", "user.name=t", "-c", "user.email=t@example.test", "commit", "-q", "-m", "c"]);
    return git(["rev-parse", "HEAD"]).trim();
  };
  const run = (range) => Bun.spawnSync([process.execPath, resolve(import.meta.dirname, "check-change-scope.mjs"), range], { cwd: dir });

  test("a file moved out of the application stays code, and docs only is docs", () => {
    // Git operations through the CLI can be slow on cold runners.
    git(["init", "-q", "-b", "main"]);
    mkdirSync(join(dir, "core"));
    mkdirSync(join(dir, "docs"));
    writeFileSync(join(dir, "core/a.rs"), "fn main() {}\n".repeat(20));
    const base = commit();
    renameSync(join(dir, "core/a.rs"), join(dir, "docs/a.rs"));
    const head = commit();
    expect(run(`${base}...${head}`).stdout.toString()).toContain("scope=code\n");
    writeFileSync(join(dir, "docs/说明.md"), "x\n");
    const next = commit();
    expect(run(`${head}..${next}`).stdout.toString()).toContain(
      "scope=docs\nplatform=false\nfrontend=false\nrust=false\ndesktop_matrix=false\nrust_packages=none\n",
    );
  }, 30000);

  test("a Rust change reports whether it touches platform code", () => {
    mkdirSync(join(dir, "core/src"), { recursive: true });
    const filler = Array.from({ length: 20 }, (_, i) => `fn f${i}() {}\n`).join("");
    writeFileSync(join(dir, "core/src/net.rs"), `#[cfg(windows)]\nfn pipe() {}\n${filler}fn plain() {}\n`);
    const base = commit();
    writeFileSync(join(dir, "core/src/net.rs"), `#[cfg(windows)]\nfn pipe() { 1; }\n${filler}fn plain() {}\n`);
    const near = commit();
    expect(run(`${base}...${near}`).stdout.toString()).toContain("scope=code\nplatform=true\n");
    writeFileSync(join(dir, "core/src/net.rs"), `#[cfg(windows)]\nfn pipe() { 1; }\n${filler}fn plain() { 1; }\n`);
    const far = commit();
    const farOut = run(`${near}...${far}`).stdout.toString();
    expect(farOut).toContain("platform=false\n");
    expect(farOut).toContain("frontend=false\nrust=true\ndesktop_matrix=true\nrust_packages=workspace\n");
  }, 30000);

  test("CLI emits narrowed host scopes for frontend-only and desktop-only commits", () => {
    mkdirSync(join(dir, "frontend/src"), { recursive: true });
    mkdirSync(join(dir, "desktop/src"), { recursive: true });
    writeFileSync(join(dir, "frontend/src/App.tsx"), "export const a = 1;\n");
    const c1 = commit();
    writeFileSync(join(dir, "frontend/src/App.tsx"), "export const a = 2;\n");
    const c2 = commit();
    expect(run(`${c1}...${c2}`).stdout.toString()).toContain(
      "scope=code\nplatform=false\nfrontend=true\nrust=false\ndesktop_matrix=false\nrust_packages=none\n",
    );
    writeFileSync(join(dir, "desktop/src/main.rs"), "fn main() {}\n");
    const c3 = commit();
    expect(run(`${c2}...${c3}`).stdout.toString()).toContain(
      "scope=code\nplatform=false\nfrontend=false\nrust=true\ndesktop_matrix=true\nrust_packages=messa-desktop\n",
    );
  }, 30000);

  test("a range that cannot be read fails", () => {
    expect(run("missing...HEAD").exitCode).not.toBe(0);
  }, 30000);
});
