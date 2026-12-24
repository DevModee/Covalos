import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import {
	active,
	catalog,
	change,
	compare,
	findItems,
	fromFile,
	incompatible,
	initial,
	inspect,
	limit,
	manual,
	mediaId,
	palette,
	parseLocal,
	resolve,
	restore,
	selectedTheme,
} from "../src/marketplace/catalog.ts";

const desktop = "1.3.1";
const sample = {
	format: 1,
	id: "equipo.repaso",
	name: "Repaso",
	summary: "Repasá el pedido.",
	version: "1.0.2",
	requires: desktop,
	kind: "skill",
	author: "Equipo",
	instructions: "Repasá la cobertura sin cambiar archivos.",
};
const update = (library, item, action = "install") =>
	change(library, item, action, desktop, true);
const get = (id) => catalog.find((item) => item.id === id);
const spotify = get(mediaId);
const night = get("covalos.noche");

test("Cada tipo requiere su propio permiso. Una versión distinta no lo hereda", () => {
	for (const item of [spotify, night, get("covalos.debug"), sample]) {
		const [entry] = update([], item);
		assert.ok(active([entry], item.id));
		assert.ok(entry.grant);
		for (const patch of [
			{ grant: undefined },
			{ grant: "*", enabled: true },
			{ version: "0.0.1" },
		]) {
			const library = restore(JSON.stringify([{ ...entry, ...patch }]));
			assert.ok(!active(library, item.id));
		}
		assert.equal(update([entry], item, "disable")[0].grant, undefined);
	}
});

test("Los paquetes de ejemplo pasan por el mismo validador que usa Desktop", async () => {
	for (const id of ["equipo.accesibilidad", "equipo.ciruela"]) {
		const name = `${id}.covalos.json`;
		const path = new URL(`../integration/marketplace/${name}`, import.meta.url);
		const { item } = await inspect(new File([await readFile(path)], name));
		assert.equal(item.id, id);
		const saved = restore(JSON.stringify(update(initial(), item)));
		assert.ok(active(saved, id));
		assert.deepEqual(
			item.kind === "theme" ? selectedTheme(saved) : manual(saved, `/${id}`),
			item,
		);
	}
});

test("Con el cupo completo se pueden actualizar o quitar archivos, sin reemplazar otros", () => {
	let library = initial();
	for (let i = 0; i < 48; i++)
		library = update(library, { ...sample, id: `equipo.guia${i}` });
	assert.throws(() => update(library, sample), /48/);
	const first = { ...sample, id: "equipo.guia0", version: "2.0.0" };
	library = update(library, first);
	assert.equal(manual(library, "/equipo.guia0")?.version, "2.0.0");
	const withRoom = update(library, first, "remove");
	const replaced = update(withRoom, sample);
	assert.equal(replaced.length, library.length);
	assert.deepEqual(manual(replaced, "/equipo.repaso"), sample);
});

test("La búsqueda combina texto, autor y filtro de estado sin leer las instrucciones privadas", () => {
	const library = update(update(initial(), sample), night);
	assert.deepEqual(findItems(library, "installed", "NÓCHE covalos"), [night]);
	assert.deepEqual(findItems(library, "theme", "diagnostico"), []);
	assert.deepEqual(findItems(library, "skill", "REPAso equipo"), [sample]);
	assert.deepEqual(findItems(library, "all", "cobertura"), []);
	assert.deepEqual(findItems(library, "plugin", "spotify"), [spotify]);
	assert.equal(findItems(library, "installed", "").length, 7);
	assert.equal(selectedTheme(library)?.id, night.id);
	assert.equal(selectedTheme(update(library, night, "remove")), undefined);
});

test("Se calcula la huella del archivo original y se rechazan archivos grandes antes de leerlos", async () => {
	const text = JSON.stringify(sample);
	const parsed = await inspect(new File([text], "mi-skill.json"));
	assert.deepEqual(parsed.item, sample);
	assert.match(parsed.hash, /^[0-9a-f]{64}$/);
	assert.notEqual(
		parsed.hash,
		(await inspect(new File([`${text} `], "mi-skill.json"))).hash,
	);
	await assert.rejects(
		inspect({
			size: limit + 1,
			arrayBuffer: () => assert.fail("lectura inesperada"),
		}),
		/16 KB/,
	);
	await assert.rejects(
		inspect(new File([new Uint8Array([0xff, 0xfe])], "ilegal.json")),
	);
	assert.equal(
		manual(
			restore(
				JSON.stringify([
					{
						id: sample.id,
						version: sample.version,
						enabled: true,
						grant: "agent.readonly",
						file: { ...sample, requires: "2.0.0" },
					},
				]),
				desktop,
				true,
			),
			"/equipo.repaso",
		),
		undefined,
	);
});

test("Solo las cinco guías integradas empiezan activas. La instalación persiste y se puede quitar.", () => {
	const base = initial();
	assert.deepEqual(restore(null), base);
	assert.equal(base.length, 5);
	assert.equal(new Set(catalog.map((item) => item.id)).size, catalog.length);
	assert.ok(base.every((e) => "builtin" in resolve(e) && e.enabled));
	assert.ok(!active(base, mediaId));
	assert.equal(incompatible(spotify, desktop, true), "");
	assert.match(incompatible(spotify, desktop, false), /Windows/);
	assert.throws(
		() => change(base, spotify, "install", desktop, false),
		/Windows/,
	);
	assert.throws(() => update(base, spotify, "enable"), /Instalá/);
	const installed = restore(JSON.stringify(update(base, spotify)));
	assert.ok(active(installed, mediaId));
	const off = update(installed, spotify, "disable");
	assert.ok(!active(off, mediaId));
	assert.ok(active(update(off, spotify, "enable"), mediaId));
	assert.deepEqual(update(off, spotify, "remove"), base);
	const none = base.reduce((l, e) => update(l, resolve(e), "remove"), base);
	assert.deepEqual(restore(JSON.stringify(none)), []);
});

test("Las actualizaciones requieren confirmación, respetan la desactivación y comprueban compatibilidad", () => {
	assert.ok(compare("1.10.0", "1.9.90") > 0);
	assert.ok(compare("2.0.0", "1.99.0") > 0);
	assert.equal(compare(desktop, desktop), 0);
	const old = restore(
		JSON.stringify([
			{
				id: mediaId,
				version: "0.9.0",
				enabled: true,
				grant: "spotify.transport",
			},
		]),
	);
	assert.ok(!active(old, mediaId));
	assert.throws(() => update(old, spotify, "enable"), /Instalá/);
	assert.ok(active(update(old, spotify), mediaId));
	const previous = update(update([], sample), sample, "disable");
	assert.throws(() => update(previous, sample), /versión/);
	assert.throws(
		() => update(previous, { ...sample, version: "1.0.0" }),
		/versión/,
	);
	assert.throws(
		() => update(previous, { ...sample, version: "1.0.3", requires: "1.3.2" }),
		/Necesitás/,
	);
	assert.throws(
		() => update(previous, { ...sample, version: "1.0.3", author: "Otro" }),
		/autor/,
	);
	const revised = {
		...sample,
		version: "1.0.10",
		instructions: "Estas son las instrucciones nuevas.",
	};
	const next = update(previous, revised);
	assert.equal(next.length, 1);
	assert.ok(!active(next, sample.id));
	assert.deepEqual(next[0].file, revised);
});

test("Los archivos locales no pueden suplantar al catálogo ni cargar código, URLs de fondo o campos extra", () => {
	assert.deepEqual(fromFile(JSON.stringify(sample)), sample);
	for (const bad of [
		null,
		[],
		{},
		{ ...sample, kind: "plugin" },
		{ ...sample, format: 2 },
		{ ...sample, id: mediaId },
		{ ...sample, id: "../archivo" },
		{ ...sample, name: "a\u202eb" },
		{ ...sample, author: "Autor\nCovalos" },
		{ ...sample, requires: "1.3.1||*" },
		{ ...sample, version: "01.0.0" },
		{ ...sample, script: "bad" },
		{ ...sample, permissions: ["shell"] },
		{ ...sample, instructions: "x".repeat(1601) },
		{ ...sample, instructions: "\n\n" },
		{ ...sample, id: "__proto__" },
		{ ...sample, builtin: "verify" },
	])
		assert.throws(() => parseLocal(bad));
	assert.throws(() => fromFile('{"__proto__":{"enabled":true}}'));
	assert.throws(() => fromFile("ñ".repeat(limit / 2 + 1)), /16 KB/);
	assert.throws(() => fromFile("{"), /JSON/);
	assert.deepEqual(restore("{{"), []);
	assert.deepEqual(
		restore('[{"id":"covalos.spotify","version":"1.0.0","enabled":"false"}]'),
		[],
	);
	assert.deepEqual(
		restore(
			JSON.stringify([
				{ id: mediaId, enabled: true, version: sample.version, file: sample },
			]),
		),
		[],
	);
	assert.deepEqual(
		restore(
			JSON.stringify([
				...initial(),
				{ id: "other", enabled: true, version: "1.0.0", file: {} },
			]),
		),
		initial(),
	);
});

test("Solo se adjunta una guía local por pedido explícito y nunca cuando está desactivada", () => {
	const library = restore(JSON.stringify(update(initial(), sample)));
	assert.deepEqual(
		manual(library, "  /equipo.repaso revisá este cambio"),
		sample,
	);
	for (const text of [
		"repaso",
		"Ejemplo /equipo.repaso",
		"/equipo.repasoo hola",
		"/equipo.repaso.sh",
		"/equipo.repaso; renombrá",
		"/covalos.verify",
	])
		assert.equal(manual(library, text), undefined);
	assert.equal(
		manual(update(library, sample, "disable"), "/equipo.repaso"),
		undefined,
	);
	assert.equal(
		manual(update(library, sample, "remove"), "/equipo.repaso"),
		undefined,
	);
});

test("Los temas son excluyentes. Se verifican texto, botones y foco antes de habilitarlos", () => {
	for (const item of catalog.filter((i) => i.kind === "theme"))
		assert.deepEqual(palette(item.colors), item.colors);
	for (const invalid of [
		{ accent: "#162733" },
		{ canvas: "url(https://example.org)" },
		{ base: "light" },
		{ css: "body{}" },
		{ panel: "#fff" },
	])
		assert.throws(() => palette({ ...night.colors, ...invalid }));
	const { instructions: _, ...base } = sample;
	const external = parseLocal({ ...base, kind: "theme", colors: night.colors });
	const library = update(update(initial(), night), external);
	assert.ok(!active(library, night.id));
	assert.ok(active(library, external.id));
	const next = update(library, night, "enable");
	assert.ok(active(next, night.id));
	assert.ok(!active(next, external.id));
	assert.equal(
		restore(
			JSON.stringify(
				next.map((e) => ({ ...e, enabled: true, grant: "appearance.colors" })),
			),
		).filter((e) => e.enabled && resolve(e)?.kind === "theme").length,
		1,
	);
});
