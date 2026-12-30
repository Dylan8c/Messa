import { describe, expect, test } from "bun:test";
import {
  classifyAreas,
  extractPrNumber,
  extractPrSummary,
  formatCollectedMarkdown,
} from "./lib/release-collect.mjs";

describe("release-collect helpers", () => {
  test("extractPrNumber parses squash-merge suffixes and merge commits", () => {
    expect(extractPrNumber("feat(mail): add swipe actions (#281)")).toBe(281);
    expect(extractPrNumber("Merge pull request #42 from user/branch")).toBe(42);
    expect(extractPrNumber("chore: tweak formatting")).toBeNull();
  });

  test("extractPrSummary prefers What changed and truncates long text", () => {
    const body = "## What changed\n\n<!-- note -->\nLine 1.\n\n## Verification\n\nDone.";
    expect(extractPrSummary(body)).toBe("Line 1.");
    expect(extractPrSummary("a".repeat(600), 20)).toBe(`${"a".repeat(20)}...`);
  });

  test("classifyAreas groups files into coarse areas", () => {
    expect(
      classifyAreas([
        "core/src/lib.rs",
        "host-rpc/src/accounts.rs",
        "desktop/src/main.rs",
        "frontend/src/App.tsx",
        "locales/en/mail.json",
        "docs/guides/zh-CN/reading.md",
        ".github/workflows/ci.yml",
      ]),
    ).toEqual(["ci/scripts", "core", "desktop", "frontend", "guides", "host-rpc", "locales"]);
  });

  test("formatCollectedMarkdown renders readable summary", () => {
    const md = formatCollectedMarkdown({
      from: "v0.6.0",
      to: "HEAD",
      items: [
        {
          shortSha: "abc1234",
          subject: "feat(mail): swipe (#281)",
          prNumber: 281,
          prTitle: "feat(mail): swipe",
          prUrl: "https://github.com/GuqierMcl/Messa/pull/281",
          labels: ["enhancement"],
          areas: ["frontend", "locales"],
          summary: "Swipe inbox messages.",
        },
        {
          shortSha: "def5678",
          subject: "fix(sync): retry IDLE (#310)",
          prNumber: 310,
          prTitle: "fix(sync): retry IDLE",
          prUrl: "https://github.com/GuqierMcl/Messa/pull/310",
          labels: ["bug"],
          areas: ["core"],
          summary: "Retry the IDLE connection after a drop.",
        },
      ],
    });
    expect(md).toContain("# Release changes (v0.6.0..HEAD)");
    expect(md).toContain("## [#281](https://github.com/GuqierMcl/Messa/pull/281) feat(mail): swipe\n");
    expect(md).toContain("**Summary**: Swipe inbox messages.");
    expect(md).toContain("## [#310](https://github.com/GuqierMcl/Messa/pull/310) fix(sync): retry IDLE\n");
  });
});
