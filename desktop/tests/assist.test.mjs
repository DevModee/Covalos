import assert from "node:assert/strict";
import test from "node:test";
import {
	heavy,
	intent,
	pressure,
	route,
	skills,
	splitTask,
} from "../src/assist/plan.ts";
import { asking } from "../src/message.ts";

const prefs = { profile: "balanced", models: {}, efforts: {} };
test("Solo se esperan respuestas a preguntas fuera de ejemplos de código", () => {
	const sample =
		"~~~text\nPregunta: ejemplo\n~~~\n````\n```\nPregunta: otro\n````";
	assert.deepEqual(asking(sample), { text: sample, list: [] });
	assert.deepEqual(asking(`${sample}\nPregunta: ¿Qué archivo?`), {
		text: sample,
		list: [{ text: "¿Qué archivo?", options: [] }],
	});
});
const models = ["opus", "sonnet", "haiku"].map((id, i) => ({
	id,
	name: id,
	efforts: ["low", "medium", "high"],
	defaultEffort: "medium",
	isDefault: !i,
	more: false,
}));
const choose = (prompt, options = prefs, retry = false) =>
	route(options, "claude-code", models, intent(prompt, retry));
test("Solo el catálogo del proveedor y los niveles admitidos", () => {
	assert.equal(choose("Cambiá el color del botón").id, "haiku");
	assert.equal(choose("Cambiá el color del botón").effort, "low");
	assert.equal(choose("Diseñá la migración de pagos").effort, "high");
	assert.equal(choose("Arreglá la autenticación").id, "opus");
	assert.equal(choose("Cambiá el color del botón", prefs, true).id, "opus");
	assert.equal(choose("Hola", { ...prefs, profile: "quality" }).effort, "high");
	assert.equal(
		choose("Implementá el carrito", { ...prefs, profile: "save" }).id,
		"sonnet",
	);
	const codex = [
		{ ...models[0], id: "coder", name: "Coder" },
		{
			...models[1],
			id: "coder-mini",
			name: "Mini",
			efforts: [],
			defaultEffort: null,
		},
	];
	const small = route(prefs, "codex", codex, intent("Rename button"));
	assert.deepEqual([small.id, small.effort], ["coder-mini", null]);
	assert.equal(route(prefs, "codex", undefined, intent("hola")).id, null);
});
test("Una selección manual no cambia ni siquiera tras un error", () => {
	const fixed = {
		...prefs,
		models: { "claude-code": "sonnet" },
		efforts: { "claude-code": "low" },
	};
	const task = choose("Seguridad de pagos", fixed, true);
	assert.deepEqual([task.auto, task.id, task.effort], [false, "sonnet", "low"]);
});
test("Las guías son selectivas y no habilitan edición", () => {
	const bug = intent("Corregí el error de cálculo");
	assert.deepEqual(skills(true, bug, false, true, false), [
		"debug",
		"test",
		"verify",
	]);
	assert.deepEqual(skills(true, bug, true, false, true), [
		"handoff",
		"clarify",
		"debug",
	]);
	assert.deepEqual(skills(false, bug, true, true, true), []);
	assert.deepEqual(skills(true, intent("Hola"), false, true, false), []);
});
const msg = (role, body) => ({ role, body, seq: 0, path: null });
test("El uso acumulado y la caché no se confunden con una ventana de contexto", () => {
	const old = pressure([
		msg("user", "123456"),
		msg("usage", "500000\n60000\n1230"),
	]);
	assert.deepEqual(old, { held: 2, size: 0, estimated: true });
	const reported = pressure([
		msg("usage", "999999\n30\n\n12000\n20000\n350\n200\n999000"),
	]);
	assert.equal(heavy(reported, "balanced", 0, 2000), true);
	assert.equal(heavy(reported, "quality", 0, 2000), false);
	const after = pressure([
		msg("usage", "123\n0\n\n88000\n90000"),
		msg("usage", "\n\n\n\n\n2000\n1000\n\n1"),
	]);
	assert.deepEqual(after, { held: 2000, size: 0, estimated: true });
	assert.equal(heavy(after, "save", 0, 9999999), false);
	assert.equal(
		heavy({ held: 41000, size: 0, estimated: true }, "balanced", 0, 3600001),
		true,
	);
});
test("La caché reciente retrasa el umbral blando y respeta el límite de ventana", () => {
	const active = pressure([
		msg("usage", "123000\n20\n\n86000\n200000\n20000\n300\n67000"),
	]);
	assert.equal(heavy(active, "balanced", 0, 1000), false);
	assert.equal(heavy(active, "balanced", 0, 301000), true);
	assert.equal(heavy({ ...active, size: 120000 }, "balanced", 0, 1000), true);
	assert.ok(intent("No cambies nada, revisá el checkout").explicitRead);
	assert.ok(intent("Solo leer, explicame cómo cambiar el título").explicitRead);
	assert.ok(intent("Solo leé el archivo").explicitRead);
});
test("Solo separar automáticamente al cambiar de tarea con suficiente evidencia", () => {
	const done = { status: "done", settled: false };
	const plan = (t, thread = done, on = true) =>
		splitTask(thread, t, "Corregí los totales del carrito", on);
	assert.equal(plan("Otra cosa: agregá un mapa").auto, true);
	assert.equal(plan("Creá una galería de fotos").auto, false);
	assert.equal(
		plan("Creá una galería de fotos", { ...done, settled: true }).auto,
		true,
	);
	assert.equal(plan("Agregá validación al carrito"), null);
	assert.equal(plan("Seguí con eso"), null);
	assert.equal(plan("Otra cosa: abrí el mapa", { status: "running" }), null);
	assert.equal(plan("Otra cosa: abrí el mapa", done, false), null);
});
test("Después de una comprobación exitosa, distingue funciones independientes", () => {
	const thread = { status: "done", settled: false };
	const next = "Implementá el login con Google";
	const prev = "Agregá cupones al carrito";
	assert.equal(splitTask(thread, next, prev, true, true).auto, true);
	assert.equal(splitTask(thread, next, prev, true, false).auto, false);
	assert.equal(
		splitTask(thread, "Agregá el login al carrito", prev, true, true),
		null,
	);
	assert.ok(intent("Explicá el error sin modificar archivos").explicitRead);
});
