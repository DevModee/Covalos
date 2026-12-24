// Exercises the built page in a hidden browser: layout, keyboard, live writing, conflicts and motion.
import assert from "node:assert/strict";
import { mkdir, readFile } from "node:fs/promises";
import { extname } from "node:path";
import { chromium } from "playwright-core";
import { approvalsUI } from "./approvals.mjs";
import { assistUI } from "./assist.mjs";
import { attentionUI } from "./attention.mjs";
import { desktopChecks } from "./desktop.mjs";
import { extrasUI } from "./extras.mjs";
import { fake } from "./fake.js";
import { graphUI } from "./graph.mjs";
import { marketplaceUI } from "./marketplace.mjs";
import { refsUI } from "./refs.mjs";
import { editorSession } from "./soak.mjs";
import { workspaceUI } from "./workspace/ui.mjs";

// Another folder and other settings, to look at the same screens in another theme.
const OUT = process.env.COVALOS_TEST_OUT ?? ".qa";
const PREFS = JSON.parse(process.env.COVALOS_TEST_PREFS ?? "{}");
const ORIGIN = "https://covalos.example.test";
const TYPES = {
	".html": "text/html",
	".js": "text/javascript",
	".css": "text/css",
	".svg": "image/svg+xml",
	".woff2": "font/woff2",
};
const { app, version } = JSON.parse(
	await readFile("src-tauri/tauri.conf.json", "utf8"),
);
await mkdir(OUT, { recursive: true });
const browser = await chromium.launch({ channel: "chrome", headless: true });

async function open(width, height, options = {}) {
	const page = await browser.newPage({
		viewport: { width, height },
		reducedMotion: options.still ? "reduce" : "no-preference",
		locale: "es-AR",
	});
	page.setDefaultTimeout(5000);
	const errors = [];
	page.on("pageerror", (e) => errors.push(e.message));
	page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
	await page.route("**/*", async (route) => {
		const url = new URL(route.request().url());
		if (options.site?.[url.href])
			return route.fulfill({
				contentType: "text/html",
				body: options.site[url.href](),
			});
		if (url.origin !== ORIGIN) return route.abort();
		const path = url.pathname === "/" ? "/index.html" : url.pathname;
		await route.fulfill({
			contentType: TYPES[extname(path)],
			// The shipped policy, so anything it would block fails here too.
			headers: { "content-security-policy": app.security.csp },
			body: await readFile(`${process.env.COVALOS_TEST_DIST ?? "dist"}${path}`),
		});
	});
	const { site, ...seed } = options;
	await page.addInitScript(fake, { prefs: PREFS, version, ...seed });
	// The window adds this to every frame. Here the window lives in another address.
	if (site)
		await page.addInitScript(
			(await readFile("src-tauri/src/picker.js", "utf8")).replace(
				"http://tauri.localhost",
				ORIGIN,
			),
		);
	await page.goto(ORIGIN);
	await page.evaluate(() => document.fonts.ready);
	return { page, errors };
}
const shot = (page, name) => page.screenshot({ path: `${OUT}/${name}.png` });
const emit = (page, ...events) =>
	page.evaluate((all) => all.forEach((e) => window.qa.emit(e)), events);
const code = (page) => page.locator(".cm-content").innerText();

async function fits(page, label) {
	const wide = await page.evaluate(() => {
		const out = [];
		if (document.documentElement.scrollWidth > innerWidth) out.push("page");
		for (const el of document.querySelectorAll(
			"button, select, textarea, h1, header, nav, aside",
		)) {
			const r = el.getBoundingClientRect();
			if (!r.width || el.closest(".strip, .tree, [popover]")) continue;
			if (r.right > innerWidth + 1 || r.left < -1)
				out.push(
					`${el.tagName}.${el.className} ${Math.round(r.left)}..${Math.round(r.right)}`,
				);
		}
		return out;
	});
	assert.deepEqual(wide, [], `overflow at ${label}`);
}
/** Luma must stand next to the caret, undistorted and inside the editor. */
/** Long lines continue under their own indentation and nothing is left outside the panel. */
async function wrapped(page) {
	const rows = await page.evaluate(() => {
		const area = document.querySelector(".cm-scroller");
		return {
			cut: area.scrollWidth > area.clientWidth || area.scrollLeft > 0,
			lines: [...document.querySelectorAll(".cm-line")].map((line) => {
				const range = document.createRange();
				range.selectNodeContents(line);
				const text = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
				const lefts = [];
				for (let n = text.nextNode(); n; n = text.nextNode())
					for (let i = 0; i < n.length; i++) {
						if (/\s/.test(n.data[i])) continue;
						range.setStart(n, i);
						range.setEnd(n, i + 1);
						const r = range.getBoundingClientRect();
						const row = lefts.find((l) => Math.abs(l.y - r.y) < 6);
						if (row) row.x = Math.min(row.x, r.x);
						else lefts.push({ x: r.x, y: r.y });
					}
				return lefts.map((l) => l.x);
			}),
		};
	});
	assert.equal(rows.cut, false, "code is cut sideways");
	const long = rows.lines.filter((l) => l.length > 1);
	assert.ok(long.length, "no line needed a second row");
	for (const [first, ...rest] of long)
		for (const x of rest)
			assert.ok(x > first + 20, `second row at ${x}, first at ${first}`);
}
async function atCaret(page, label) {
	assert.equal(await page.locator(".cm-luma").count(), 1);
	// Let the text that was still being written arrive.
	await page.waitForTimeout(500);
	const box = await page.evaluate(() => {
		const rect = (s) => document.querySelector(s).getBoundingClientRect();
		const [luma, caret, area] = [".cm-luma i", ".cm-luma", ".cm-scroller"].map(
			rect,
		);
		const gap = (a, b, c, d) => Math.max(a - d, c - b, 0);
		return {
			at: [luma, caret, area].map((r) => [r.x, r.y, r.right, r.bottom]),
			ratio: +(luma.width / luma.height).toFixed(2),
			near:
				Math.hypot(
					gap(luma.left, luma.right, caret.left, caret.right),
					gap(luma.top, luma.bottom, caret.top, caret.bottom),
				) < 6,
			inside:
				luma.left >= area.left - 1 &&
				luma.right <= area.right + 1 &&
				luma.top >= area.top - 1,
		};
	});
	assert.deepEqual(
		{ ...box, at: undefined },
		{ ratio: 1.25, near: true, inside: true, at: undefined },
		`${label} ${JSON.stringify(box.at)}`,
	);
}
/** Text contrast against the nearest painted background. */
const contrast = (page) =>
	page.evaluate(() => {
		const ctx = Object.assign(document.createElement("canvas"), {
			width: 1,
			height: 1,
		}).getContext("2d", { willReadFrequently: true });
		const rgba = (c) => {
			ctx.clearRect(0, 0, 1, 1);
			ctx.fillStyle = c;
			ctx.fillRect(0, 0, 1, 1);
			return [...ctx.getImageData(0, 0, 1, 1).data];
		};
		const light = (c) => {
			const [r, g, b] = c.map((n) => {
				const v = n / 255;
				return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
			});
			return 0.2126 * r + 0.7152 * g + 0.0722 * b;
		};
		const low = new Set();
		for (const el of document.querySelectorAll("body *")) {
			const own = [...el.childNodes].some(
				(n) => n.nodeType === 3 && n.data.trim(),
			);
			if (
				!own ||
				!el.checkVisibility({ opacityProperty: true }) ||
				el.closest(":disabled, .sr, option")
			)
				continue;
			let bg;
			for (let p = el; p && !bg; p = p.parentElement) {
				const c = rgba(getComputedStyle(p).backgroundColor);
				if (c[3] > 250) bg = c;
			}
			const [a, b] = [
				light(rgba(getComputedStyle(el).color).slice(0, 3)),
				light(bg.slice(0, 3)),
			].sort((x, y) => y - x);
			const ratio = (a + 0.05) / (b + 0.05);
			if (ratio < 4.5)
				low.add(
					`${el.tagName}.${el.className} "${el.textContent.trim().slice(0, 24)}" ${ratio.toFixed(2)}`,
				);
		}
		return [...low];
	});

const checks = {
	approvals: () => approvalsUI({ open, shot, emit, fits }),
	attention: () => attentionUI({ open, shot, emit, fits }),
	marketplace: () => marketplaceUI({ open, shot, fits, emit }),
	assist: () => assistUI({ open, shot, fits, emit }),
	refs: () => refsUI({ open, shot, fits }),
	extras: () => extrasUI({ open, shot, fits, emit }),
	graph: () => graphUI({ open, shot, fits, emit }),
	...(process.argv.slice(2).includes("workspace")
		? { workspace: () => workspaceUI({ open, shot, fits }) }
		: {}),
	...(process.argv.slice(2).includes("soak")
		? { soak: () => editorSession({ open, shot, fits }) }
		: {}),
	...desktopChecks({ open, emit, shot, fits, code }),
	async tree() {
		const { page, errors } = await open(1280, 760, { still: true });
		await page.getByRole("button", { name: /· IDE$/ }).click();
		await page.getByRole("button", { name: "Nuevo archivo o carpeta" }).click();
		await page
			.getByRole("button", { name: "Nuevo archivo", exact: true })
			.click();
		await page.getByLabel("Ruta dentro del proyecto").fill("src/total.ts");
		await page.getByText("Crear", { exact: true }).click();
		await page.getByRole("tab", { name: "total.ts" }).waitFor();
		await page.getByRole("button", { name: "Acciones de total.ts" }).click();
		await page
			.getByText("Renombrar o mover", { exact: true })
			.filter({ visible: true })
			.click();
		await page.getByLabel("Ruta dentro del proyecto").fill("monto.ts");
		await page.getByText("Aplicar", { exact: true }).click();
		await page.getByRole("tab", { name: "monto.ts" }).waitFor();
		await page.getByRole("button", { name: "Acciones de monto.ts" }).click();
		await page
			.getByRole("button", { name: "Mover a la papelera", exact: true })
			.click();
		await shot(page, "tree-confirm");
		await page.getByRole("button", { name: "Volver" }).click();
		await page.getByRole("tab", { name: "monto.ts" }).waitFor();
		await page.getByRole("button", { name: "Acciones de monto.ts" }).click();
		await page
			.getByRole("button", { name: "Mover a la papelera", exact: true })
			.click();
		await page.getByRole("button", { name: "Enviar a la papelera" }).click();
		await page
			.getByRole("tab", { name: "monto.ts" })
			.waitFor({ state: "detached" });
		assert.deepEqual(errors, []);
		await page.close();
	},
	async session() {
		const { page, errors } = await open(1280, 760, {
			still: true,
			prefs: { welcome: "last" },
		});
		await page.locator(".resume button").first().click();
		await page.locator(".said").last().waitFor();
		await page
			.getByRole("button", { name: "Editor junto a la conversación" })
			.click();
		await page.locator(".tree .entry").first().click();
		for (const name of ["order.ts", "refund.ts"])
			await page.locator(".tree button").filter({ hasText: name }).click();
		const bar = page.getByRole("separator", { name: "Ancho de conversación" });
		await bar.focus();
		await bar.press("ArrowRight");
		const width = await page.locator(".chat").evaluate((e) => e.clientWidth);
		await shot(page, "session-before");
		await page.reload();
		await page.locator(".cm-content").waitFor();
		assert.equal(await page.getByRole("tab", { name: "order.ts" }).count(), 1);
		assert.equal(
			await page
				.getByRole("tab", { name: "refund.ts", selected: true })
				.count(),
			1,
		);
		assert.equal(
			await page.locator(".chat").evaluate((e) => e.clientWidth),
			width,
		);
		await page.locator(".said").last().waitFor();
		await shot(page, "session-after");
		await page
			.getByRole("button", { name: "Nueva tarea", exact: true })
			.first()
			.click();
		await page
			.locator(".resume button")
			.filter({ hasText: "src/refund.ts" })
			.waitFor();
		assert.deepEqual(errors, []);
		await page.close();
	},
	async caption() {
		const { page, errors } = await open(1280, 760);
		await page.getByRole("button", { name: "Maximizar" }).click();
		await page.getByRole("button", { name: "Restaurar ventana" }).click();
		await page.getByRole("button", { name: "Maximizar" }).waitFor();
		await shot(page, "caption");
		assert.deepEqual(errors, []);
		await page.close();
	},
	async layout() {
		await Promise.all(
			[700, 1024, 1280].flatMap((width) =>
				["dark", "dim", "light"].map(async (theme) => {
					const height = width === 700 ? 480 : width === 1024 ? 720 : 760;
					const { page, errors } = await open(width, height, {
						still: true,
						completed: true,
						prefs: { theme, nav: width > 900 },
					});
					const name = `${width}-${theme}`;
					await page.getByRole("heading", { name: /^¡Buen/ }).waitFor();
					await fits(page, `${name} home`);
					assert.deepEqual(await contrast(page), [], `contrast ${name} home`);
					await shot(page, `${name}-home`);
					if (width > 900)
						await page
							.getByRole("button", { name: /Corregir el total/ })
							.first()
							.click();
					else {
						await page.keyboard.press("Control+b");
						await page
							.getByRole("button", { name: /Corregir el total/ })
							.first()
							.click();
						await page.keyboard.press("Control+b");
					}
					await page.locator(".said").last().waitFor();
					await page.locator(".tool .path").last().click();
					await page.locator(".cm-content").waitFor();
					assert.match(await code(page), /l\.price \* l\.quantity/);
					await fits(page, `${name} task`);
					assert.deepEqual(await contrast(page), [], `contrast ${name} task`);
					await shot(page, `${name}-task`);
					await page.getByRole("button", { name: /· IDE$/ }).click();
					await page
						.getByRole("button", { name: /Abrir la conversación/ })
						.click();
					await page.locator(".said").last().waitFor();
					await fits(page, `${name} ide`);
					assert.deepEqual(await contrast(page), [], `contrast ${name} ide`);
					await shot(page, `${name}-ide`);
					await page.keyboard.press("Control+,");
					await page.getByRole("heading", { name: "Ajustes" }).waitFor();
					await fits(page, `${name} settings`);
					assert.deepEqual(
						await contrast(page),
						[],
						`contrast ${name} settings`,
					);
					if (width === 1280) await shot(page, `${name}-settings`);
					assert.deepEqual(errors, [], name);
					await page.close();
				}),
			),
		);
	},

	async live() {
		const { page, errors } = await open(1280, 760);
		await page.getByLabel("Tarea para Luma").fill("Corregí el total");
		await page.keyboard.press("Enter");
		await page.getByRole("button", { name: "Detener" }).waitFor();
		assert.equal(
			await page.locator(".composer .luma").getAttribute("data-mood"),
			"thinking",
		);
		const thread = "t9";
		await emit(
			page,
			{ type: "text", thread, text: "Falta multiplicar por " },
			{ type: "text", thread, text: "la cantidad." },
		);
		await page.getByText("Falta multiplicar por la cantidad.").waitFor();
		await emit(
			page,
			{
				type: "message",
				thread,
				message: {
					seq: 2,
					role: "agent",
					body: "Falta multiplicar por la cantidad.",
					path: null,
				},
			},
			{ type: "write", thread, path: "src/refund.ts", old: "sum + l.price, 0" },
		);
		await page.locator(".cm-content").waitFor();
		assert.equal(
			await page.getByText("Falta multiplicar por la cantidad.").count(),
			1,
		);
		// Following: the file opened alone, and its text grows with the stream.
		await emit(page, {
			type: "writeText",
			thread,
			text: "sum + l.price * l.qua",
		});
		await page.waitForFunction(() =>
			document
				.querySelector(".cm-content")
				.textContent.includes("l.price * l.qua)"),
		);
		assert.equal(
			await page.locator(".composer .luma").getAttribute("data-mood"),
			"working",
		);
		assert.equal(
			await page.locator(".cm-content").getAttribute("contenteditable"),
			"false",
		);
		await atCaret(page, "in the middle");
		const contentWidth = () =>
			page.locator(".cm-content").evaluate((e) => e.clientWidth);
		const wide = await contentWidth();
		assert.ok(wide > 540, `El código quedó en ${wide}px`);
		await shot(page, "live-writing");
		await page.getByRole("button", { name: "Panel de archivos" }).click();
		await page.waitForFunction(
			(initial) =>
				document.querySelector(".cm-content").clientWidth < initial - 150,
			wide,
		);
		await atCaret(page, "after opening the tree");
		await wrapped(page);
		await emit(
			page,
			{ type: "writeText", thread, text: "ntity, 0" },
			{ type: "writeEnd", thread },
		);
		await page.evaluate(() =>
			window.qa.disk(
				"src/refund.ts",
				window.qa.files["src/refund.ts"].replace(
					"l.price, 0",
					"l.price * l.quantity, 0",
				),
			),
		);
		await page.waitForFunction(
			() =>
				document
					.querySelector(".cm-content")
					.getAttribute("contenteditable") === "true",
		);
		assert.match(await code(page), /l\.price \* l\.quantity, 0\)/);
		assert.equal(await page.locator(".cm-fresh").count(), 1);
		assert.equal(await page.locator(".cm-luma").count(), 0);
		await emit(page, { type: "status", thread, status: "done" });
		await page.waitForFunction(
			() => document.querySelector(".composer .luma").dataset.mood === "done",
		);
		await shot(page, "live-done");

		// The change can be compared with the last commit.
		if (
			await page
				.getByRole("button", { name: "Mostrar cambios", exact: true })
				.isVisible()
		)
			await page
				.getByRole("button", { name: "Mostrar cambios", exact: true })
				.click();
		await page.getByRole("tab", { name: /Cambios/ }).click();
		await page.locator(".change").click();
		await page.locator(".cm-deletedChunk").waitFor();
		await shot(page, "compare");
		await page.getByRole("button", { name: "Dejar de comparar" }).click();

		// A file that was streamed but never written goes back to what is on disk.
		await page.waitForTimeout(50);
		await emit(
			page,
			{ type: "write", thread, path: "src/nope.ts", old: null },
			{ type: "writeText", thread, text: "export {}" },
		);
		await page.getByRole("tab", { name: "nope.ts" }).waitFor();
		await page.locator(".cm-luma").waitFor();
		await atCaret(page, "on the first line");
		// A burst from the provider flows in like writing instead of appearing at once.
		const burst = `\n// ${"palabra ".repeat(30)}fin`;
		await emit(page, { type: "writeText", thread, text: burst });
		const flow = await page.evaluate(
			(end) =>
				new Promise((done) => {
					const doc = document.querySelector(".cm-content");
					const seen = new Set();
					const start = performance.now();
					const step = () => {
						seen.add(doc.textContent.length);
						const over = doc.textContent.includes(end);
						if (!over && performance.now() - start < 3000)
							return requestAnimationFrame(step);
						done({ over, steps: seen.size, ms: performance.now() - start });
					};
					step();
				}),
			"fin",
		);
		assert.ok(flow.over && flow.steps > 12, `flow ${JSON.stringify(flow)}`);
		assert.ok(flow.ms < 1500, `behind the agent by ${flow.ms} ms`);
		const room = await page.evaluate(() => {
			const area = document
				.querySelector(".cm-scroller")
				.getBoundingClientRect();
			// The next text starts on a new line, so measure from where the code begins.
			const left = document
				.querySelector(".cm-line")
				.getBoundingClientRect().left;
			return Math.floor((area.right - left - 60) / 8.1) - 9;
		});
		await emit(page, {
			type: "writeText",
			thread,
			text: `\n\nexport {}${"x".repeat(room)}`,
		});
		await page.waitForFunction(() =>
			document.querySelector(".cm-content").textContent.includes("xxx"),
		);
		await atCaret(page, "at the right edge");
		await shot(page, "live-edge");
		await emit(page, { type: "writeEnd", thread });
		// Hooks can delay the real save, so the proposal waits for the agent's next step.
		await page.waitForTimeout(1200);
		assert.equal(await page.getByRole("tab", { name: "nope.ts" }).count(), 1);
		await emit(page, { type: "text", thread, text: "No pude crearlo." });
		await page
			.getByRole("tab", { name: "nope.ts" })
			.waitFor({ state: "detached" });
		assert.deepEqual(errors, []);
		await page.close();
	},

	async edits() {
		const { page, errors } = await open(1280, 760);
		await page.keyboard.press("Control+p");
		await page.getByRole("combobox").last().fill("refu");
		await page.locator("#f0", { hasText: "refund.ts" }).waitFor();
		await shot(page, "find");
		await page.keyboard.press("Enter");
		await page.locator(".cm-content").click();
		await page.keyboard.press("Control+Home");
		await page.keyboard.type("// mío\n");
		await page.getByText("sin guardar").waitFor({ state: "attached" });
		assert.ok(
			await page.evaluate(() =>
				window.qa.calls.some(([n, a]) => n === "guard" && a.dirty),
			),
		);
		// Someone else saves the same file: nothing is lost and saving waits for a decision.
		await page.evaluate(() =>
			window.qa.disk("src/refund.ts", "// del agente\n"),
		);
		await page.getByText("El archivo cambió en el disco").waitFor();
		assert.match(await code(page), /\/\/ mío/);
		await page.locator(".cm-content").press("Control+s");
		assert.equal(
			await page.evaluate(() => window.qa.files["src/refund.ts"]),
			"// del agente\n",
		);
		await shot(page, "conflict");
		await page.getByRole("button", { name: "Conservar lo mío" }).click();
		await page.locator(".cm-content").press("Control+s");
		await page.waitForFunction(() =>
			window.qa.files["src/refund.ts"].startsWith("// mío\nimport"),
		);
		await page.getByText("sin guardar").waitFor({ state: "detached" });
		// Typing keeps the page still while the agent writes elsewhere.
		await page.keyboard.type("x");
		await emit(page, {
			type: "write",
			thread: "t1",
			path: "src/order.ts",
			old: null,
		});
		await page.waitForTimeout(150);
		assert.equal(
			await page
				.locator('.tab[data-active="true"]')
				.innerText()
				.then((t) => t.includes("refund.ts")),
			true,
		);
		// Late answers from another project are ignored.
		await page.evaluate(() =>
			window.qa.emit({ epoch: 7, type: "text", thread: "t1", text: "ajeno" }),
		);
		assert.equal(await page.getByText("ajeno").count(), 0);
		assert.deepEqual(errors, []);
		await page.close();
	},

	async states() {
		const first = await open(1280, 760, { open: false });
		await first.page.getByRole("button", { name: "Elegir carpeta" }).waitFor();
		await first.page.waitForTimeout(700);
		await shot(first.page, "first-run");
		assert.deepEqual(first.errors, []);
		const off = await open(1024, 720, { ready: false, still: true });
		await off.page.getByText("Instalá Claude Code o Codex").waitFor();
		assert.equal(
			await off.page.locator(".home .luma").getAttribute("data-mood"),
			"offline",
		);
		await off.page.getByLabel("Tarea para Luma").fill("x");
		assert.ok(
			await off.page.getByRole("button", { name: "Enviar" }).isDisabled(),
		);
		await shot(off.page, "offline");
		await Promise.all([first.page.close(), off.page.close()]);
	},

	async chat() {
		const { page, errors } = await open(1280, 760);
		await page
			.getByRole("button", { name: /Corregir el total/ })
			.first()
			.click();
		await page.locator(".said").last().waitFor();
		const say = (seq, role, body, path = null) => ({
			type: "message",
			thread: "t1",
			message: { seq, role, body, path },
		});
		await emit(
			page,
			...Array.from({ length: 12 }, (_, i) => [
				say(20 + i * 5, "user", `Ahora revisá el caso ${i + 1}.`),
				say(21 + i * 5, "tool", "Read\nsrc/order.ts", "src/order.ts"),
				say(22 + i * 5, "tool", "Bash\nnpm test"),
				say(23 + i * 5, "tool", "Bash\nnpm run lint"),
				say(
					24 + i * 5,
					"agent",
					"Listo. El cálculo ahora usa la cantidad y las pruebas pasan sin cambios en el descuento.",
				),
			]).flat(),
		);
		// IntersectionObserver can deliver the new rows after the next paint.
		await page.waitForFunction(
			() =>
				document.querySelectorAll(".rail button").length > 30 &&
				document.querySelectorAll('.rail [data-seen="true"]').length > 2,
		);
		// New messages keep the end in view, clear of the composer that floats over it.
		const last = await page.locator(".said").last().boundingBox();
		const composer = await page.locator(".composer").boundingBox();
		assert.ok(last.y + last.height < composer.y, "the last answer is readable");
		assert.equal(
			await page.getByText("Leyó 1 archivo y ejecutó 2 comandos").count(),
			12,
		);
		assert.ok((await page.locator(".rail button").count()) > 30);
		await page
			.locator('.rail [data-seen="true"]')
			.nth(2)
			.waitFor({ state: "attached" });
		await page.locator(".messages").hover();
		await page.mouse.wheel(0, -900);
		const end = page.getByRole("button", { name: "Ir al final" });
		await end.waitFor();
		await page.waitForTimeout(300);
		await shot(page, "chat");
		await end.click();
		await end.waitFor({ state: "detached" });
		await page.locator(".actions summary").last().click();
		await page.getByText("npm run lint").last().waitFor();
		assert.deepEqual(errors, []);
		await page.close();
	},

	async models() {
		const { page, errors } = await open(1280, 760);
		const button = page.locator(".model-button");
		await page.waitForFunction(() =>
			document.querySelector(".model-button").textContent.includes("Opus 5.6"),
		);
		await button.click();
		const panel = page.getByRole("dialog", { name: /Modelo/ });
		const names = () =>
			panel.locator(".model-list > button > .clip").allInnerTexts();
		assert.equal((await names()).length, 4);
		await panel.getByRole("button", { name: "Mostrar más" }).click();
		assert.equal((await names()).length, 6);
		await panel.getByLabel("Buscar modelos").fill("sonnet 5.6");
		assert.deepEqual(await names(), ["Sonnet 5.6"]);
		await page.keyboard.press("Enter");
		assert.match(await button.innerText(), /Sonnet 5\.6/);
		// The choice is for the next message, and the shortcut picks by position.
		await button.click();
		// The panel takes the keys once its search box has the focus.
		await page.locator("[aria-label='Buscar modelos']:focus").waitFor();
		await page.keyboard.press("Control+3");
		await button.click();
		await panel.getByRole("button", { name: "Alto", exact: true }).click();
		const box = await panel.boundingBox();
		assert.ok(
			box.x >= 0 && box.y >= 0 && box.x + box.width <= 1280,
			"panel fits",
		);
		assert.deepEqual(await contrast(page), [], "contrast of the panel");
		await shot(page, "models");
		await page.keyboard.press("Escape");
		await page.getByLabel("Tarea para Luma").fill("Hola");
		await page.keyboard.press("Enter");
		await page.getByRole("button", { name: "Detener" }).waitFor();
		const task = await page.evaluate(
			() => window.qa.calls.find(([n]) => n === "turn_start")[1].task,
		);
		assert.deepEqual(
			[task.model, task.effort, task.edits],
			["fable", "high", true],
		);

		// A resolved task leaves the list and can come back.
		const row = page.getByRole("button", {
			name: "Resolver Corregir el total",
		});
		await row.focus();
		await row.press("Enter");
		await page
			.locator('[data-brief="true"]')
			.getByText("Corregir el total de las devoluciones")
			.waitFor();
		await page
			.getByRole("button", { name: "Reabrir Corregir el total" })
			.press("Enter");
		await row.waitFor({ state: "attached" });
		assert.deepEqual(errors, []);
		await page.close();
	},

	async motion() {
		const { page } = await open(1280, 760);
		await page.locator(".home .luma").waitFor();
		// Luma may only animate what the compositor can move without layout or paint.
		const names = await page.evaluate(() => {
			const all = document
				.querySelector(".home .luma")
				.getAnimations({ subtree: true });
			return {
				count: all.length,
				props: [
					...new Set(
						all.flatMap((a) => a.effect.getKeyframes().flatMap(Object.keys)),
					),
				].filter(
					(k) =>
						!["offset", "computedOffset", "easing", "composite"].includes(k),
				),
			};
		});
		assert.ok(names.count >= 5, `${names.count} Luma animations`);
		assert.deepEqual(names.props.sort(), ["opacity", "transform"]);
		const box = () =>
			page.locator(".home .luma-body svg").first().boundingBox();
		const [a] = [await box()];
		await page.waitForTimeout(900);
		const b = await box();
		assert.ok(Math.abs(a.y - b.y) > 1, "Luma floats");
		const fps = await page.evaluate(
			() =>
				new Promise((done) => {
					const times = [];
					const tick = (t) =>
						times.push(t) < 121
							? requestAnimationFrame(tick)
							: done(120000 / (times[120] - times[0]));
					requestAnimationFrame(tick);
				}),
		);
		console.log(`  motion: ${fps.toFixed(1)} fps while floating`);
		assert.ok(fps > 55, `${fps} fps`);

		// Freeze icon gestures and check no ancestor cuts a stroke.
		const cdp = await page.context().newCDPSession(page);
		await cdp.send("DOM.enable");
		await cdp.send("CSS.enable");
		const { root } = await cdp.send("DOM.getDocument");
		const { nodeIds } = await cdp.send("DOM.querySelectorAll", {
			nodeId: root.nodeId,
			selector: "button:has(svg.lucide)",
		});
		for (const nodeId of nodeIds)
			await cdp.send("CSS.forcePseudoState", {
				nodeId,
				forcedPseudoClasses: ["hover"],
			});
		const cut = await page.evaluate(() => {
			const bad = new Set();
			let seen = 0;
			for (const phase of [0, 0.25, 0.45, 0.7, 0.9])
				for (const svg of document.querySelectorAll("button svg.lucide")) {
					if (!svg.checkVisibility()) continue;
					for (const anim of svg.getAnimations({ subtree: true })) {
						seen++;
						anim.pause();
						const t = anim.effect.getTiming();
						anim.currentTime = t.delay + t.duration * phase;
					}
					if (getComputedStyle(svg).overflow !== "visible")
						bad.add(`${svg.classList} clips`);
					for (const part of svg.children) {
						const r = part.getBoundingClientRect();
						for (let p = svg.parentElement; p; p = p.parentElement) {
							if (getComputedStyle(p).overflow === "visible") continue;
							const c = p.getBoundingClientRect();
							if (
								r.left < c.left - 0.5 ||
								r.right > c.right + 0.5 ||
								r.top < c.top - 0.5 ||
								r.bottom > c.bottom + 0.5
							)
								bad.add(`${svg.classList} by ${p.className || p.tagName}`);
						}
					}
				}
			return { bad: [...bad], seen };
		});
		assert.ok(cut.seen > 5, "icon gestures ran");
		assert.deepEqual(cut.bad, []);
		await page.close();

		for (const options of [{ still: true }, { prefs: { motion: "off" } }]) {
			const quiet = await open(1280, 760, options);
			await quiet.page.locator(".home .luma").waitFor();
			assert.equal(
				await quiet.page.evaluate(() => document.getAnimations().length),
				0,
			);
			await quiet.page.close();
		}
	},
};

const only = process.argv.slice(2);
for (const name of only)
	if (!Object.hasOwn(checks, name)) {
		await browser.close();
		throw new Error(`Prueba desconocida: ${name}`);
	}
let failed = 0;
// These measure frames, so each gets the machine to itself.
const { motion, switching, ...rest } = checks;
const run = async ([name, check]) => {
	const from = Date.now();
	try {
		await check();
		console.log(`ok   ${name} ${Date.now() - from} ms`);
	} catch (e) {
		failed++;
		console.log(`FAIL ${name}\n${e.stack}`);
	}
};
try {
	const queue = Object.entries(rest).filter(
		([n]) => !only.length || only.includes(n),
	);
	while (queue.length) await Promise.all(queue.splice(0, 3).map(run));
	for (const [name, check] of Object.entries({ switching, motion }))
		if (!only.length || only.includes(name)) await run([name, check]);
} finally {
	await browser.close();
}
process.exit(failed ? 1 : 0);
