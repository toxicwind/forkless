// path-utils.ts — shared cross-platform path normalization and safety guards
// for takeover scripts (Windows, MSYS /c/..., Cygwin /cygdrive/c/..., POSIX).
import { homedir } from "node:os";
import { resolve } from "node:path";

export function normalizeCrossPlatformPath(
  input: string,
  platform: NodeJS.Platform = process.platform,
): string {
  const raw = input.trim();
  if (!raw) return raw;

  // Cygwin: /cygdrive/<drive>/...
  const cyg = /^\/cygdrive\/([a-zA-Z])(?:\/(.*))?$/.exec(raw);
  if (cyg) {
    const drive = cyg[1].toUpperCase();
    const rest = (cyg[2] ?? "").replace(/\\/g, "/");
    if (platform === "win32") return rest ? `${drive}:/${rest}` : `${drive}:/`;
    return rest ? `/${drive.toLowerCase()}/${rest}` : `/${drive.toLowerCase()}`;
  }

  // MSYS / Git Bash: /<drive>/... (only single-letter drive prefixes)
  const msys = /^\/([a-zA-Z])\/(.*)$/.exec(raw);
  if (msys && platform === "win32") {
    const drive = msys[1].toUpperCase();
    const rest = msys[2].replace(/\\/g, "/");
    return rest ? `${drive}:/${rest}` : `${drive}:/`;
  }

  // Windows drive path: C:\foo\bar -> C:/foo/bar
  if (/^[a-zA-Z]:[\\/]/.test(raw)) {
    const normalized = raw.replace(/\\/g, "/").replace(/\/+$/, "");
    return normalized.length === 2 ? `${normalized}/` : normalized;
  }

  if (platform === "win32") {
    return raw.replace(/\\/g, "/").replace(/\/+$/, "") || "/";
  }
  return resolve(raw);
}

export function defaultDevRoot(
  platform: NodeJS.Platform = process.platform,
  env: NodeJS.ProcessEnv = process.env,
): string {
  const explicit = env.DEV_ROOT?.trim();
  if (explicit) return normalizeCrossPlatformPath(explicit, platform);
  if (platform === "win32") return "C:/dev";
  const home = env.HOME || homedir();
  return resolve(home, "dev");
}

export function pathsEqual(
  a: string,
  b: string,
  platform: NodeJS.Platform = process.platform,
): boolean {
  const na = normalizeCrossPlatformPath(a, platform).replace(/\\/g, "/").replace(/\/+$/, "");
  const nb = normalizeCrossPlatformPath(b, platform).replace(/\\/g, "/").replace(/\/+$/, "");
  if (platform === "win32") return na.toLowerCase() === nb.toLowerCase();
  return na === nb;
}

/**
 * Strip // line comments and /* ... *\/ block comments while preserving
 * string and template literal contents so embedded shell commands remain visible
 * to safety checks, and neutralizing regex literals so pattern definitions do
 * not trigger false positives.
 */
export function stripCommentsAndRegex(src: string): string {
  let out = "";
  let i = 0;
  const n = src.length;
  let state: "code" | "line" | "block" | "single" | "double" | "template" | "regex" = "code";
  let regexClass = false;
  let lastSig = "";

  while (i < n) {
    const ch = src[i];
    const next = i + 1 < n ? src[i + 1] : "";

    if (state === "line") {
      if (ch === "\n") {
        out += "\n";
        state = "code";
      }
      i++;
      continue;
    }

    if (state === "block") {
      if (ch === "*" && next === "/") {
        state = "code";
        i += 2;
      } else {
        if (ch === "\n") out += "\n";
        i++;
      }
      continue;
    }

    if (state === "single" || state === "double" || state === "template") {
      const quote = state === "single" ? "'" : state === "double" ? '"' : "`";
      out += ch;
      if (ch === "\\" && i + 1 < n) {
        out += next;
        i += 2;
        continue;
      }
      if (ch === quote) state = "code";
      i++;
      continue;
    }

    if (state === "regex") {
      if (ch === "\\" && i + 1 < n) {
        i += 2;
        continue;
      }
      if (ch === "[") regexClass = true;
      else if (ch === "]") regexClass = false;
      else if (ch === "/" && !regexClass) {
        state = "code";
        i++;
        while (i < n && /[a-z]/i.test(src[i])) i++;
        continue;
      }
      if (ch === "\n") {
        out += "\n";
        state = "code";
      }
      i++;
      continue;
    }

    // state === "code"
    if (ch === "/" && next === "/") {
      state = "line";
      i += 2;
      continue;
    }
    if (ch === "/" && next === "*") {
      state = "block";
      i += 2;
      continue;
    }
    if (ch === "'") {
      state = "single";
      out += ch;
      lastSig = ch;
      i++;
      continue;
    }
    if (ch === '"') {
      state = "double";
      out += ch;
      lastSig = ch;
      i++;
      continue;
    }
    if (ch === "`") {
      state = "template";
      out += ch;
      lastSig = ch;
      i++;
      continue;
    }
    if (ch === "/" && (lastSig === "" || "=(,[!&|?:;{}".includes(lastSig))) {
      state = "regex";
      regexClass = false;
      i++;
      continue;
    }

    out += ch;
    if (!/\s/.test(ch)) lastSig = ch;
    i++;
  }

  return out;
}

const FORBIDDEN_RESET_RE = new RegExp("\\breset\\s+-" + "-hard\\b");

/**
 * Returns the first offending non-comment, non-regex line containing a
 * destructive `reset --hard` invocation, or null when clean.
 */
export function findHardResetViolation(src: string): string | null {
  const cleaned = stripCommentsAndRegex(src);
  for (const line of cleaned.split("\n")) {
    if (FORBIDDEN_RESET_RE.test(line)) {
      return line.trim();
    }
  }
  return null;
}
