/**
 * verify-fluxling.mjs — playwright-style scripted assertions on the fluxling
 * control plane (TB-B04). Ego/drover lane blocked (browse extension unpaired,
 * needs `browse pair` — a user action), so the same assertions run headless
 * over HTTP fetch. Receipt: exit code + per-check output.
 *
 *   node scripts/verify-fluxling.mjs [base-url]
 */
const BASE = process.argv[2] ?? process.env.FLUXLING_URL ?? "http://127.0.0.1:25130";
let failures = 0;

function check(name, ok, detail) {
  const tag = ok ? "PASS" : "FAIL";
  if (!ok) failures++;
  console.log(`${tag} ${name}${detail ? ` — ${detail}` : ""}`);
}

// TB-B02 equivalent: /api/doctor renders DOCTOR OK
{
  const t0 = Date.now();
  const res = await fetch(`${BASE}/api/doctor`);
  const doc = await res.json();
  check("doctor.ok", res.ok && doc.ok === true, `http ${res.status} ok=${doc.ok} ms=${Date.now() - t0}`);
  check("doctor.DOCTOR_OK", (doc.lines ?? []).some((l) => l.includes("DOCTOR OK")), doc.lines?.slice(-1)[0]);
  check("doctor.no_warn", !(doc.lines ?? []).some((l) => l.startsWith("WARN")), `${(doc.lines ?? []).filter((l) => l.startsWith("WARN")).length} warns`);
}

// TB-B03 equivalent: /api/manifest kilo:5 omp:19 patches
{
  const t0 = Date.now();
  const res = await fetch(`${BASE}/api/manifest`);
  const m = await res.json();
  const lanes = m.manifest?.lanes ?? m.lanes ?? {};
  const kilo = Object.keys(lanes["kilo-latest"]?.patches ?? {}).length;
  const omp = Object.keys(lanes["omp-latest"]?.patches ?? {}).length;
  check("manifest.kilo5", kilo === 5, `kilo-latest patches=${kilo}`);
  check("manifest.omp19", omp === 19, `omp-latest patches=${omp}`);
  check("manifest.latency", Date.now() - t0 < 5000, `ms=${Date.now() - t0}`);
}

// TB-B01 equivalent: control-plane HTML shell serves
{
  const res = await fetch(BASE);
  const html = await res.text();
  check("ui.serves", res.ok && html.includes("app"), `http ${res.status}, html ${html.length}B`);
  check("ui.title", /fluxling|Fluxling|<div id="app">/.test(html), "shell div present");
}

console.log(failures === 0 ? "\nVERIFY: all green" : `\nVERIFY: ${failures} failures`);
process.exit(failures === 0 ? 0 : 1);
