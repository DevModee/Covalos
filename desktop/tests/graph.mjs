// The map of the project: the parts of an app, and the web of its files.
import assert from "node:assert/strict";

/** A project of `rows` by seven kinds of file, each using the ones a real one would. */
function project(rows) {
	const kinds = [
		(n) => `src/pages/Pantalla${n}.tsx`,
		(n) => `src/components/Pieza${n}.tsx`,
		(n) => `src/lib/regla${n}.ts`,
		(n) => `api/ruta${n}.ts`,
		(n) => `src/db/tabla${n}.ts`,
		(n) => `src/styles/hoja${n}.css`,
		(n) => `tests/caso${n}.test.ts`,
	];
	const files = Array.from({ length: rows * 7 }, (_, i) =>
		kinds[i % 7](Math.floor(i / 7)),
	);
	const uses = { 0: [1, 2, 5], 1: [2, 5], 2: [4], 3: [2, 4], 6: [2] };
	const links = files.flatMap((_, i) =>
		(uses[i % 7] ?? []).flatMap((t) => [
			[i, Math.floor(i / 7) * 7 + t],
			[i, ((i * 3) % 4) * 7 + t],
		]),
	);
	return {
		files: [...files, "suelto.md"],
		links: [...new Map(links.map((l) => [l.join(), l])).values()],
		about: [
			...files.map((f) => (f.includes("regla0") ? "Suma los importes." : null)),
			null,
		],
		names: [
			...files.map((f) =>
				f.includes("regla")
					? [
							["total", 3],
							["redondear", 9],
						]
					: [],
			),
			[],
		],
		partial: false,
	};
}

export async function graphUI({ open, shot, fits, emit }) {
	const { page, errors } = await open(1280, 760);
	const button = (name) => page.getByRole("button", { name, exact: true });
	const load = (graph) =>
		page.evaluate((g) => {
			window.qa.graph = g;
		}, graph);
	const used = (body, seq, path) =>
		emit(page, {
			type: "message",
			thread: "t1",
			message: { seq, role: "tool", body, path },
		});
	await page
		.locator(".task")
		.filter({ hasText: "Corregir el total" })
		.first()
		.click();
	await page.locator(".messages .asked").first().waitFor();
	await load(project(13));
	await button("Mapa del proyecto").click();
	const canvas = page.locator(".net canvas");
	const side = page.locator(".net-side");
	await canvas.waitFor();
	const inked = () =>
		canvas.evaluate((c) => {
			const { data } = c.getContext("2d").getImageData(0, 0, c.width, c.height);
			let n = 0;
			for (let i = 3; i < data.length; i += 4) if (data[i] > 60) n++;
			return n;
		});
	await page.waitForTimeout(1500);
	assert.ok((await inked()) > 1500, "the web is drawn");
	assert.ok((await side.locator(".net-groups li").count()) >= 3);
	assert.match(await side.innerText(), /1 archivo suelto no aparece/);
	await used("Read\nsrc/lib/regla0.ts", 990, "src/lib/regla0.ts");
	await used("Edit\napi/ruta1.ts", 991, "api/ruta1.ts");
	await page.waitForTimeout(250);
	await shot(page, "graph");
	await fits(page, "graph");

	// It finds a file by what it has inside, and says what a change would reach.
	const search = page.getByLabel("Buscar en el grafo");
	await search.fill("redondear");
	assert.ok((await side.locator("li").count()) > 5);
	await search.fill("regla0");
	await search.press("Enter");
	await page.waitForTimeout(900);
	const node = page.locator(".net-node");
	assert.match(await node.innerText(), /Suma los importes\./);
	assert.match(await node.innerText(), /puede afectar a \d+ archivos/);
	assert.match(await node.innerText(), /Lo usan[\s\S]*Usa[\s\S]*Tiene adentro/);
	await shot(page, "graph-node");
	await fits(page, "graph, one file");
	await button("Quitar la selección").click();

	// A walk in a few steps, and back to everything.
	await page.locator(".net-start").click();
	assert.match(await side.innerText(), /Paso 1 de \d/);
	while (await button("Siguiente").isVisible())
		await button("Siguiente").click();
	await page.waitForTimeout(700);
	await shot(page, "graph-tour");
	await button("Terminar").click();
	await page.locator(".net-start").waitFor();

	// The arrows, the wheel and dragging.
	await canvas.focus();
	const visited = new Set();
	for (const side of ["Right", "Down", "Left", "Up", "Left"]) {
		await page.keyboard.press(`Arrow${side}`);
		visited.add(await node.locator("strong").innerText());
	}
	assert.ok(visited.size > 2, `the arrows walk the web (${visited.size})`);
	await page.keyboard.press("Escape");
	await node.waitFor({ state: "detached" });
	await button("Ver todo el grafo").click();
	await page.waitForTimeout(700);
	const box = await canvas.boundingBox();
	const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
	const look = () => canvas.evaluate((c) => c.toDataURL());
	const before = await look();
	await page.mouse.move(x, y);
	await page.mouse.wheel(0, -900);
	await page.mouse.down();
	await page.mouse.move(x + 60, y + 30, { steps: 6 });
	await page.mouse.up();
	await page.waitForTimeout(500);
	assert.notEqual(await look(), before);
	await shot(page, "graph-near");
	await button("Ver todo el grafo").click();

	// A group can be hidden, and only this task shown.
	const group = side.locator(".net-groups button").first();
	const full = await inked();
	await group.click();
	assert.equal(await group.getAttribute("aria-pressed"), "false");
	await page.mouse.move(5, 5);
	await page.waitForTimeout(700);
	assert.notEqual(await inked(), full);
	await group.click();
	await button("Solo esta tarea").click();
	await page.waitForTimeout(700);
	await shot(page, "graph-task");
	await button("Solo esta tarea").click();

	// The same in plain words.
	await button("Simple").click();
	const part = (name) => page.locator(".part").filter({ hasText: name });
	await part("Pantallas").waitFor();
	assert.match(await part("Lógica").innerText(), /Reglas y cálculos/);
	assert.match(await part("Servidor").innerText(), /1 cambio/);
	await part("Lógica").click();
	const about = page.locator(".parts-about");
	assert.match(await about.innerText(), /Lógica usa Datos/);
	assert.match(await about.innerText(), /Si la cambiás, revisá Pantallas/);
	await page.waitForTimeout(300);
	await shot(page, "graph-simple");
	await fits(page, "map, parts");
	await button("Grafo").click();

	// In light, and in a small window.
	await page.evaluate(() => {
		document.documentElement.dataset.theme = "light";
	});
	await page.waitForTimeout(900);
	await shot(page, "graph-light");
	await page.setViewportSize({ width: 700, height: 460 });
	await page.waitForTimeout(700);
	await shot(page, "graph-small");
	await fits(page, "graph, small window");
	await button("Cerrar el mapa").click();

	// A big project opens without freezing.
	await page.setViewportSize({ width: 1280, height: 760 });
	await load(project(130));
	const worst = await page.evaluate(async () => {
		let last = performance.now();
		let most = 0;
		const until = last + 3000;
		document.querySelector('[aria-label="Mapa del proyecto"]').click();
		await new Promise((done) => {
			const step = (t) => {
				most = Math.max(most, t - last);
				last = t;
				t < until ? requestAnimationFrame(step) : done();
			};
			requestAnimationFrame(step);
		});
		return Math.round(most);
	});
	console.log(`  graph: 910 files, worst frame ${worst} ms`);
	assert.ok(worst < 400, `it froze ${worst} ms`);
	await shot(page, "graph-big");
	// What is touched opens the file and leaves the map.
	await search.fill("regla0");
	await side.locator("li button").first().click();
	await page.locator(".net-names button").first().click();
	await page.locator(".map").waitFor({ state: "detached" });
	assert.deepEqual(errors, []);
	await page.close();
}
