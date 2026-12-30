import { describe, expect, test } from "bun:test";
import { parseArgs, planChangedTests } from "./test-changed.mjs";

describe("parseArgs", () => {
  test("parses flags and range", () => {
    expect(parseArgs([])).toEqual({ base: "", range: "", dryRun: false });
    expect(parseArgs(["--dry-run", "--base", "HEAD~2"])).toEqual({ base: "HEAD~2", range: "", dryRun: true });
    expect(parseArgs(["origin/main...HEAD", "--dry-run"])).toEqual({
      base: "",
      range: "origin/main...HEAD",
      dryRun: true,
    });
  });

  test("rejects unknown flags", () => {
    expect(() => parseArgs(["--bogus"])).toThrow("Unknown argument");
  });
});

describe("planChangedTests", () => {
  const alwaysExists = () => true;

  test("skips everything for docs-only changes", () => {
    expect(planChangedTests(["README.md", "docs/architecture/overview.md"], { fileExists: alwaysExists })).toEqual([]);
  });

  test("uses vitest related for scoped frontend edits without touching Rust", () => {
    const plan = planChangedTests(["frontend/src/features/mail/view.tsx"], { fileExists: alwaysExists });
    expect(plan).toEqual([
      {
        label: "Frontend related tests (1 file)",
        command: "bun",
        args: ["run", "--cwd", "frontend", "vitest", "related", "--run", "--passWithNoTests", "src/features/mail/view.tsx"],
      },
    ]);
  });

  test("falls back to full frontend tests when vitest config or locales change", () => {
    const plan = planChangedTests(["frontend/vitest.config.ts"], { fileExists: alwaysExists });
    expect(plan).toEqual([{ label: "Frontend tests (full)", command: "bun", args: ["run", "frontend:test"] }]);
  });

  test("prepares placeholder sidecar and runs only messa-desktop for desktop-only changes", () => {
    const plan = planChangedTests(["desktop/src/tray.rs"], { hasNextest: false, fileExists: alwaysExists });
    expect(plan).toEqual([
      { label: "Prepare placeholder MCP sidecar", command: "bun", args: ["scripts/mcp-sidecar.mjs", "--placeholder"] },
      {
        label: "Rust tests (cargo test: messa-desktop)",
        command: "cargo",
        args: ["test", "--locked", "-p", "messa-desktop"],
      },
    ]);
  });

  test("runs host-rpc and its direct host dependents without messa-core", () => {
    const plan = planChangedTests(["host-rpc/src/accounts.rs"], { hasNextest: true, fileExists: alwaysExists });
    expect(plan.map((s) => s.args)).toEqual([
      ["scripts/mcp-sidecar.mjs", "--placeholder"],
      ["nextest", "run", "--locked", "-p", "messa-host-rpc", "-p", "messa-desktop"],
    ]);
  });

  test("runs workspace Rust tests when core/ changes", () => {
    const plan = planChangedTests(["core/src/app.rs"], { hasNextest: true, fileExists: alwaysExists });
    expect(plan.map((s) => s.args)).toEqual([
      ["scripts/mcp-sidecar.mjs", "--placeholder"],
      ["nextest", "run", "--locked", "--workspace"],
    ]);
  });
});
