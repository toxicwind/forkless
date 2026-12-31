import { describe, expect, test } from "bun:test";
import {
  defaultDevRoot,
  findHardResetViolation,
  normalizeCrossPlatformPath,
  pathsEqual,
  stripCommentsAndRegex,
} from "./path-utils.ts";

describe("normalizeCrossPlatformPath", () => {
  test("converts MSYS paths on win32", () => {
    expect(normalizeCrossPlatformPath("/c/dev/forkless", "win32")).toBe("C:/dev/forkless");
    expect(normalizeCrossPlatformPath("/c/Users/snackyslaptop/.ssh/config", "win32")).toBe(
      "C:/Users/snackyslaptop/.ssh/config",
    );
  });

  test("converts Cygwin /cygdrive/ paths on win32 and posix", () => {
    expect(normalizeCrossPlatformPath("/cygdrive/c/dev/oh-my-pi", "win32")).toBe("C:/dev/oh-my-pi");
    expect(normalizeCrossPlatformPath("/cygdrive/c/dev/oh-my-pi", "linux")).toBe("/c/dev/oh-my-pi");
  });

  test("normalizes Windows backslashes and trailing slashes", () => {
    expect(normalizeCrossPlatformPath("C:\\dev\\forkless\\", "win32")).toBe("C:/dev/forkless");
    expect(normalizeCrossPlatformPath("C:\\dev\\", "win32")).toBe("C:/dev");
    expect(normalizeCrossPlatformPath("C:\\", "win32")).toBe("C:/");
  });

  test("uses DEV_ROOT override in defaultDevRoot", () => {
    expect(defaultDevRoot("linux", { DEV_ROOT: "/home/user/workspace", HOME: "/home/user" })).toBe(
      "/home/user/workspace",
    );
    expect(defaultDevRoot("win32", {})).toBe("C:/dev");
  });
});

describe("pathsEqual", () => {
  test("compares Windows paths case-insensitively across slash styles", () => {
    expect(pathsEqual("C:\\dev\\Forkless\\", "/c/dev/forkless", "win32")).toBe(true);
    expect(pathsEqual("C:/dev/a", "C:/dev/b", "win32")).toBe(false);
  });

  test("compares POSIX paths case-sensitively", () => {
    expect(pathsEqual("/home/user/workspace", "/home/user/workspace/", "linux")).toBe(true);
    expect(pathsEqual("/home/user/Workspace", "/home/user/workspace", "linux")).toBe(false);
  });
});

describe("findHardResetViolation", () => {
  test("ignores comments and regex literals mentioning reset --hard", () => {
    const clean = [
      "// NEVER reset --hard on a repo we did not create.",
      "/* Also do not run git reset --hard origin/main */",
      "const re = /reset\\s+--hard/;",
      `sh("git reset -q HEAD -- .", repo);`,
    ].join("\n");
    expect(findHardResetViolation(clean)).toBeNull();
  });

  test("detects an actual shell command invoking git reset --hard", () => {
    const bad = [
      "// safe comment",
      `sh("git reset --hard origin/main", repo);`,
    ].join("\n");
    expect(findHardResetViolation(bad)).toBe(`sh("git reset --hard origin/main", repo);`);
  });

  test("detects template-literal git reset --hard invocations", () => {
    const bad = "execSync(`git reset  --hard HEAD~1`);";
    expect(findHardResetViolation(bad)).toBe(bad);
  });

  test("stripCommentsAndRegex preserves safe code", () => {
    const src = "// ignore\nconst x = 1; /* block */ const r = /reset --hard/;";
    expect(stripCommentsAndRegex(src)).toContain("const x = 1;");
    expect(stripCommentsAndRegex(src)).not.toContain("ignore");
    expect(stripCommentsAndRegex(src)).not.toContain("reset --hard");
  });
});
