// Checks the license of every npm package in package-lock.json against the
// allow list in deny.toml, so Rust and npm dependencies follow one policy.
// Dependency-free on purpose: it runs in CI before anything is installed.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function allowedLicenses() {
  const deny = readFileSync(join(root, "deny.toml"), "utf8");
  const licenses = deny.slice(deny.indexOf("[licenses]"));
  const block = /^allow\s*=\s*\[([\s\S]*?)\]/m.exec(licenses);
  if (!block) throw new Error("deny.toml has no [licenses] allow list");
  return new Set([...block[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]));
}

// SPDX-style expression: "A OR B" is fine when one side is allowed,
// "A AND B" needs both. Parentheses are dropped; unknown ids fail.
function isAllowed(expression, allowed) {
  const clean = expression.replace(/[()]/g, "").trim();
  return clean.split(" OR ").some((alternative) =>
    alternative.split(" AND ").every((id) => allowed.has(id.trim())),
  );
}

function licenseOf(pkg) {
  const value = pkg.license;
  if (typeof value === "string") return value;
  if (value && typeof value.type === "string") return value.type;
  return undefined;
}

const allowed = allowedLicenses();
const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
const packages = Object.entries(lock.packages ?? {}).filter(([path]) => path !== "");

const problems = packages.flatMap(([path, pkg]) => {
  const license = licenseOf(pkg);
  if (license === undefined) return [`${path}: no license field in package-lock.json`];
  if (!isAllowed(license, allowed)) return [`${path}: license "${license}" is not allowed`];
  // GPL-3.0 projects may build and test with MPL-2.0 tools, such as axe-core. In the app itself
  // the source of those files would have to be offered too, so that needs a decision first.
  if (license === "MPL-2.0" && !pkg.dev) return [`${path}: MPL-2.0 is for development only`];
  return [];
});

if (problems.length > 0) {
  console.error(problems.join("\n"));
  console.error(`${problems.length} package(s) fail the license policy in deny.toml`);
  process.exit(1);
}
console.log(`${packages.length} npm packages pass the license policy`);
