import assert from "node:assert/strict";
import test from "node:test";
import { setImmediate as turn } from "node:timers/promises";
import { EditorState } from "@codemirror/state";
import { forTransport, textOnly } from "../../src/workspace/adapters.ts";
import { enabled } from "../../src/workspace/plans.ts";
import { shadowQueue } from "../../src/workspace/shadow.ts";
import { signals } from "../../src/workspace/signals.ts";

test("Core sigue disponible sin un catálogo de pago y no habilita contratos", () => {
	const catalog = { plan: "core", features: [] };
	assert.ok(enabled(catalog, "editor") && enabled(catalog, "byok"));
	assert.equal(enabled(catalog, "shadow"), false);
	const feature = {
		key: "shadow",
		availability: "local",
		included: true,
		enabled: true,
	};
	const check = (value) =>
		enabled({ plan: "pro", features: [{ ...feature, ...value }] }, "shadow");
	assert.ok(check({}));
	assert.ok(!check({ included: false }));
	assert.ok(!check({ enabled: false }));
	assert.ok(!check({ availability: "experimentalContract" }));
});

test("Una consulta de texto conserva los ajustes del otro proveedor", () => {
	const original = {
		edits: true,
		model: "configured",
		effort: "high",
		budget: 3,
		prompt: "Revisar",
		thread: "t1",
	};
	for (const provider of ["opencode", "terminal"]) {
		const task = Object.freeze({ ...original, provider });
		assert.ok(textOnly(provider));
		assert.throws(
			() =>
				forTransport({
					...task,
					images: [{ media: "image/png", data: "AAEC" }],
				}),
			/imágenes/,
		);
		assert.deepEqual(forTransport(task), {
			...task,
			edits: false,
			model: null,
			effort: null,
			budget: null,
		});
		assert.equal(task.model, "configured");
		assert.deepEqual(forTransport({ ...task, approve: true }), {
			...task,
			approve: true,
			edits: true,
			model: null,
			effort: null,
			budget: null,
		});
		assert.equal(
			forTransport({ ...task, approve: true, edits: false }).edits,
			false,
		);
	}
	for (const provider of ["claude-code", "codex"]) {
		const task = {
			...original,
			provider,
			images: [{ media: "image/png", data: "AAEC" }],
		};
		assert.equal(forTransport(task), task);
	}
});

test("El relevo conserva solo rangos y el error de la terminal actual", () => {
	const state = EditorState.create({ doc: "a\nb\nc" });
	const tx = state.update({
		changes: [
			{ from: 0, insert: "contenido privado" },
			{ from: 4, insert: "x\ny" },
		],
	});
	const events = [];
	const off = signals.subscribe((epoch, path) => events.push([epoch, path]));
	signals.edit(10, "src/a.ts", tx);
	signals.edit(10, "src/a.ts", state.update({ selection: { anchor: 1 } }));
	signals.edit(10, ".env.production", tx);
	signals.edit(10, ".git/config", tx);
	signals.edit(10, "config/server.p12", tx);
	off();
	signals.terminal(10, "\x1b[3");
	signals.terminal(10, "1mTypeError: falta la");
	signals.terminal(10, " fecha\x1b[0m\r\n");
	const cursor = { path: "src/a.ts", line: 2, column: 1 };
	const snapshot = signals.freeze(10, "  Comprobar  ", cursor);
	cursor.line = 99;
	assert.equal(snapshot.cursor.line, 2);
	assert.equal(snapshot.intention, "Comprobar");
	assert.equal(snapshot.terminalError, "TypeError: falta la fecha");
	assert.deepEqual(snapshot.recent, [
		{ path: "src/a.ts", firstLine: 3, lastLine: 4 },
		{ path: "src/a.ts", firstLine: 1, lastLine: 1 },
	]);
	assert.deepEqual(events, [[10, "src/a.ts"]]);
	assert.doesNotMatch(JSON.stringify(snapshot), /privado|\.env/);
	assert.ok(
		Object.isFrozen(snapshot.recent[0]) && Object.isFrozen(snapshot.cursor),
	);
	signals.clearTerminal(10);
	assert.equal(signals.freeze(10, "x", null).terminalError, null);
	signals.terminal(10, "ERROR: Bearer ABC\r\n");
	assert.equal(
		signals.freeze(10, "x", { ...cursor, path: "credentials.json" }).cursor,
		null,
	);
	assert.equal(signals.freeze(10, "x", null).terminalError, null);
	signals.terminal(10, `Error: ${"x".repeat(513)}\r\n`);
	assert.equal(signals.freeze(10, "x", null).terminalError, null);
	assert.equal(snapshot.terminalError, "TypeError: falta la fecha");
});

test("Al cambiar de proyecto se descartan también las señales tardías", () => {
	const state = EditorState.create({ doc: "antes" });
	const change = state.update({ changes: { from: 0, insert: "edición" } });
	signals.edit(20, "lib.ts", change);
	signals.terminal(20, "Error TS1020\n");
	signals.terminal(21, "0 failed\n");
	signals.terminal(20, "Fatal: viejo\n");
	signals.edit(20, "viejo.ts", change);
	assert.throws(() => signals.freeze(20, "viejo", null), /stale/);
	assert.deepEqual(signals.freeze(21, "nuevo", null), {
		intention: "nuevo",
		cursor: null,
		recent: [],
		terminalError: null,
	});
	for (let i = 0; i < 20; i++) signals.edit(21, `${i}.ts`, change);
	assert.equal(signals.freeze(21, "nuevo", null).recent.length, 8);
});

test("Shadow agrupa ráfagas y nunca publica un resultado anterior", async (t) => {
	t.mock.timers.enable({ apis: ["setTimeout"] });
	const reports = [],
		errors = [],
		runs = [];
	const queue = shadowQueue({
		buffer: (paths) => paths,
		check: (batch) => {
			const { promise, resolve, reject } = Promise.withResolvers();
			runs.push({ batch, resolve, reject });
			return promise;
		},
		publish: (value) => reports.push(value),
		error: (reason) => errors.push(reason),
	});
	queue.changed("a");
	t.mock.timers.tick(749);
	queue.changed("a");
	t.mock.timers.tick(749);
	assert.equal(runs.length, 0);
	t.mock.timers.tick(1);
	assert.deepEqual(runs[0].batch, ["a"]);
	queue.changed("b");
	queue.changed("c");
	t.mock.timers.tick(900);
	assert.equal(runs.length, 1);
	runs[0].resolve("anterior");
	await turn();
	assert.deepEqual(runs[1].batch, ["a", "b", "c"]);
	assert.deepEqual(reports, []);
	runs[1].resolve("actual");
	await turn();
	assert.deepEqual(reports, ["actual"]);
	queue.changed("d");
	t.mock.timers.tick(750);
	assert.deepEqual(runs[2].batch, ["d"]);
	queue.stop();
	runs[2].reject("tardío");
	queue.changed("e");
	t.mock.timers.tick(800);
	await turn();
	assert.deepEqual(errors, []);
	assert.equal(runs.length, 3);
});

test("Shadow se recupera ante un error y evita verificar si ya se cerró el archivo", async (t) => {
	t.mock.timers.enable({ apis: ["setTimeout"] });
	const errors = [],
		reports = [];
	const queue = shadowQueue(
		{
			buffer: (paths) => paths.filter((p) => p !== "cerrado"),
			async check(batch) {
				if (batch[0] === "error") throw Error("local");
				return batch;
			},
			publish: (value) => reports.push(value),
			error: (e) => errors.push(e.message),
		},
		1,
	);
	for (const file of ["cerrado", "error", "válido"]) {
		queue.changed(file);
		t.mock.timers.tick(1);
		await turn();
	}
	assert.deepEqual(errors, ["local"]);
	assert.deepEqual(reports, [["válido"]]);
	queue.stop();
});
