// A new command needs the Rust handler, both allow lists, IPC and its test double.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (p) => readFileSync(p, "utf8");
const json = (p) => JSON.parse(read(p));
const manifest = json("package.json");
const cfg = json("src-tauri/tauri.conf.json");
const cargo = read("src-tauri/Cargo.toml");
const lock = read("src-tauri/Cargo.lock");
const v = manifest.version;
for (const actual of [
	cfg.version,
	json("package-lock.json").version,
	json("package-lock.json").packages[""].version,
	cargo.match(/^version = "([^"]+)"/m)?.[1],
	lock.match(/name = "covalos-desktop"\s+version = "([^"]+)"/)?.[1],
])
	assert.equal(actual, v, "Las versiones de Covalos Desktop deben coincidir");
const list = read("src-tauri/src/main.rs").match(
	/generate_handler!\[([\s\S]+?)\]/,
)?.[1];
assert.ok(list);
const commands = list
	.split(",")
	.map((s) => s.trim().split("::").pop())
	.filter(Boolean)
	.sort();
const generated = [
	...read("src-tauri/build.rs").matchAll(/"([a-z][a-z_0-9]*)"/g),
]
	.map((m) => m[1])
	.sort();
const permitted = cfg.app.security.capabilities.find(
	(c) => c.identifier === "main-window",
).permissions;
assert.deepEqual(generated, commands);
assert.deepEqual(
	permitted.map((p) => p.replace(/^allow-/, "").replaceAll("-", "_")).sort(),
	commands,
);
const ipc = read("src/ipc.ts") + read("src/refs/ipc.ts"),
	fake = read("tests/fake.js");
for (const name of commands) {
	assert.ok(ipc.includes(`"${name}"`), `Falta IPC para ${name}`);
	assert.ok(fake.includes(`${name}:`), `Falta simulación para ${name}`);
}
console.log(`ok   Covalos ${v} · ${commands.length} comandos`);
