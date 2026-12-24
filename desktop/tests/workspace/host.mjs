import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";

/** Only the Rust test binary is accepted. Never start Desktop or a provider. */
export async function host(plan) {
	const exe = process.env.COVALOS_QA_HOST;
	assert.match(
		exe ?? "",
		/covalos_desktop-[a-f0-9]+(?:\.exe)?$/,
		"Falta el binario de pruebas de Desktop",
	);
	const child = spawn(
		exe,
		[
			"--ignored",
			"--exact",
			"workspace_bridge::stdio::workspace_stdio",
			"--nocapture",
			"--test-threads=1",
		],
		{
			env: { ...process.env, COVALOS_QA_PLAN: plan },
			windowsHide: true,
			stdio: ["pipe", "pipe", "inherit"],
		},
	);
	const exit = once(child, "exit");
	const reader = createInterface({ input: child.stdout })[
		Symbol.asyncIterator
	]();
	async function read(prefix) {
		for (;;) {
			const { done, value } = await reader.next();
			assert.ok(!done, "El host de prueba cerró la conexión");
			if (value.startsWith(prefix)) return value.slice(prefix.length);
		}
	}
	await read("@ready");
	let chain = Promise.resolve();
	return {
		call(action) {
			const result = chain.then(async () => {
				child.stdin.write(`${JSON.stringify(action)}\n`);
				return JSON.parse(await read("@answer "));
			});
			chain = result.then(() => undefined);
			return result;
		},
		async close() {
			await chain;
			child.stdin.end("end\n");
			assert.equal((await exit)[0], 0);
		},
	};
}
