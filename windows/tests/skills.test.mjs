import assert from "node:assert/strict";
import { test } from "node:test";
import { installId, pending, removeId, risks } from "../src/core/skills.ts";

const recs = (over = {}) => ({
  install: [
    { source: "o/r", skill: "react-best-practices", reason: "React", confidence: 0.9, installs: 10 },
    { source: "o/r", skill: "vitest-testing", reason: "Vitest", confidence: 0.6, installs: 3 },
    { source: "o/r", skill: "already-here", reason: "x", confidence: 0.8, installs: 1 },
  ],
  remove: [{ skill: "swiftui-tips", reason: "no Swift" }, { skill: "gone-already", reason: "x" }],
  keep: [],
  by: "rules",
  at: 1,
  problems: [],
  dismissed: [],
  canUndo: false,
  ai: false,
  ...over,
});
const installed = (names) => names.map((name) => ({ name, path: `/p/${name}`, scope: "project", agents: [], source: null, sourceUrl: null, sourceType: null, description: "", skillMd: null, edited: false, allowedTools: [] }));

test("recommendations hide what is installed, dismissed or already gone", () => {
  const p = pending(recs({ dismissed: [installId({ source: "o/r", skill: "vitest-testing" })] }), installed(["already-here", "swiftui-tips"]));
  assert.deepEqual(p.install.map((r) => r.skill), ["react-best-practices"]);
  assert.deepEqual(p.remove.map((r) => r.skill), ["swiftui-tips"]);
  const kept = pending(recs({ dismissed: [removeId("swiftui-tips")] }), installed(["swiftui-tips"]));
  assert.deepEqual(kept.remove, []);
});

test("ids match the backend's", () => {
  assert.equal(installId({ source: "anthropics/skills", skill: "pdf" }), "install:anthropics/skills@pdf");
  assert.equal(removeId("pdf"), "remove:pdf");
});

test("a preview's risks are its allowed tools and scripts", () => {
  const r = risks({ frontmatter: { name: "x", description: "y", allowedTools: ["Bash"] }, scripts: ["scripts/run.sh"] });
  assert.deepEqual(r, { tools: ["Bash"], scripts: ["scripts/run.sh"] });
  assert.deepEqual(risks({ frontmatter: { name: null, description: null, allowedTools: [] }, scripts: [] }), { tools: [], scripts: [] });
});

// ── Settings → Skills and Permissions (owner, 2 Dec) ──────────────────────────
import { ago, filterSkills, looksLikeRepo } from "../src/core/skills.ts";

const skill = (over) => ({ name: "x", path: "/p/x", scope: "project", agents: [], source: null, sourceUrl: null, sourceType: null, description: "", skillMd: null, edited: false, allowedTools: [], ...over });

test("installed skills are searched by name, description and source, and filtered", () => {
  const list = [
    skill({ name: "pdf", description: "Fill PDF forms", source: "anthropics/skills", sourceType: "github" }),
    skill({ name: "release-notes", description: "Write release notes", edited: true }),
    skill({ name: "docx", description: "Word files", source: "/home/me/skills", sourceType: "local" }),
  ];
  assert.deepEqual(filterSkills(list, "", "all").map((s) => s.name), ["pdf", "release-notes", "docx"]);
  assert.deepEqual(filterSkills(list, "FORMS", "all").map((s) => s.name), ["pdf"]);
  assert.deepEqual(filterSkills(list, "anthropics", "all").map((s) => s.name), ["pdf"]);
  assert.deepEqual(filterSkills(list, "", "github").map((s) => s.name), ["pdf"]);
  assert.deepEqual(filterSkills(list, "", "mine").map((s) => s.name), ["release-notes"]);
  assert.deepEqual(filterSkills(list, "", "edited").map((s) => s.name), ["release-notes"]);
  assert.deepEqual(filterSkills(list, "", "updates", { pdf: "available", docx: "current" }).map((s) => s.name), ["pdf"]);
  assert.deepEqual(filterSkills(list, "nothing here", "all"), []);
});

test("what people paste is checked before GitHub is asked", () => {
  for (const ok of ["anthropics/skills", "https://github.com/o/r", "github.com/o/r/tree/main/x", "o/r/skills/pdf", "git@github.com:o/r.git"]) assert.ok(looksLikeRepo(ok), ok);
  for (const bad of ["", "skills", "https://gitlab.com/o/r", "C:\\skills"]) assert.ok(!looksLikeRepo(bad), bad);
});

test("dates read as how long ago", () => {
  const now = Date.UTC(2026, 11, 2);
  assert.equal(ago(now - 3 * 86400_000, now, "en"), "3 days ago");
  assert.equal(ago(now - 2 * 3600_000, now, "en"), "2 hours ago");
  assert.equal(ago(now - 5_000, now, "en"), "now");
});

test("permissions are grouped, counted and explained", async () => {
  const { installFakeDom } = await import("./fakedom.mjs");
  installFakeDom();
  const { grouped, summary, agentTools, plainTool, logLine } = await import("../src/settings/permissions.ts");
  const tool = (id, permission = "allow", def = "allow") => ({ id, label: id, description: "", permission, default: def, alwaysAsks: id === "close_app" });
  const tools = [tool("open_url"), tool("close_app", "ask", "ask"), tool("sound", "deny"), tool("brand_new")];
  const g = grouped(tools);
  assert.deepEqual(g.map(([name, list]) => [name, list.map((x) => x.id)]), [
    ["Web and browser", ["open_url"]], ["Apps and windows", ["close_app"]], ["Sound and music", ["sound"]], ["Other", ["brand_new"]],
  ]);
  assert.deepEqual(summary(tools), { allow: 2, ask: 1, deny: 1 });
  const a = agentTools([skill({ name: "a", allowedTools: ["Bash(npm run *)", "Read"] }), skill({ name: "b", allowedTools: ["Read"] })]);
  assert.deepEqual(a.map((x) => [x.tool, x.skills]), [["Bash(npm run *)", ["a"]], ["Read", ["a", "b"]]]);
  assert.equal(plainTool("Bash(npm run *)"), "Run commands in a terminal: npm run *");
  assert.equal(plainTool("mcp__thing"), "mcp__thing");
  assert.deepEqual(logLine({ tool: "open_url", args: '{"url":"https://x.y"}', outcome: "done", at: 0 }, tools), { who: "open_url", what: "Done", detail: "https://x.y" });
  assert.equal(logLine({ tool: "sound", args: '{"permission":"ask"}', outcome: "permission changed", at: 0 }, tools).what, "Permission changed: Ask every time");
  assert.equal(logLine({ tool: "skills", args: "{}", outcome: "skills installed", at: 0 }, tools).who, "Skills");
});
