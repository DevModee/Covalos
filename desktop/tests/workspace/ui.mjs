import assert from "node:assert/strict";
import { host } from "./host.mjs";

const button = (page, name) => page.getByRole("button", { name, exact: true });
const label = "Herramientas del proyecto";

async function checkLayout(page) {
	const overflow = await page.locator(".ws-dialog").evaluate((dialog) => {
		const out = [];
		for (const el of [
			dialog,
			...dialog.querySelectorAll(
				"button, input, textarea, select, .ws-body, .ws-pair, .ws-sections",
			),
		]) {
			if (!el.getBoundingClientRect().width) continue;
			if (el.scrollWidth > el.clientWidth + 1)
				out.push([el.className, el.scrollWidth, el.clientWidth]);
		}
		return out;
	});
	assert.deepEqual(overflow, []);
}

async function attach(page, backend) {
	await page.exposeFunction("nativeWorkspace", (action) =>
		backend.call(action),
	);
	await page.evaluate(() => {
		window.qa.workspaceAction = async (action) => {
			const result = await window.nativeWorkspace(action);
			if ("Err" in result) throw result.Err;
			// Only provider discovery varies with the machine. No CLI may run in
			// this test. The stdio host explicitly rejects a comparison.
			if (action.kind === "catalog")
				result.Ok.providers =
					result.Ok.catalog.plan === "pro" ? ["claude-code", "codex"] : [];
			return result.Ok;
		};
	});
}

async function arenaProgress(page, dialog, shot) {
	await page.evaluate(() => {
		const fallback = window.qa.workspaceAction;
		window.qa.workspaceAction = (action, notify) => {
			if (action.kind === "cancel") {
				window.qa.stopArena("Comparación detenida.");
				return null;
			}
			if (action.kind !== "arena") return fallback(action);
			return new Promise((resolve, reject) => {
				window.qa.stopArena = reject;
				window.qa.finishArena = () =>
					resolve({
						path: action.request.path,
						base: "0123456789",
						candidates: action.request.providers.map((provider, i) => ({
							provider,
							task: `qa-${i}`,
							elapsedMs: i ? 6200 : 4700,
							usage: { bytes: i ? 0 : 12, changed: [], runs: 1 },
							outcome: i
								? { kind: "failed", reason: "Prueba de error" }
								: { kind: "changed", diff: "+ ejemplo" },
						})),
					});
				window.qa.stepArena = notify;
				for (const provider of action.request.providers)
					notify({ provider, stage: "generating", elapsedMs: 0 });
			});
		};
	});
	const tree = dialog.locator(".arena-tree");
	const start = button(dialog, "Comparar propuestas");
	await start.click();
	await tree.getByText("2 en curso").waitFor();
	await page.evaluate(() => {
		for (const [provider, stage, elapsedMs] of [
			["claude-code", "validating", 4100],
			["claude-code", "changed", 4700],
			["codex", "validating", 5100],
		])
			window.qa.stepArena({ provider, stage, elapsedMs });
	});
	await tree.getByText("1 en curso").waitFor();
	const first = tree.locator("details").first();
	assert.equal(await first.locator("time").innerText(), "4,7 s");
	await first.locator("summary").click();
	await first.getByText(/Validando archivo ·/).waitFor();
	await checkLayout(page);
	await shot(page, "arena-progreso");
	await page.setViewportSize({ width: 700, height: 510 });
	await checkLayout(page);
	await page.evaluate(() => window.qa.finishArena());
	await tree.getByText("1 con error").waitFor();
	await dialog.getByText("Prueba de error").waitFor();
	assert.equal(await button(dialog, "Revisar en el editor").count(), 1);
	assert.equal(await first.locator("time").innerText(), "4,7 s");
	await checkLayout(page);
	await page.setViewportSize({ width: 1280, height: 760 });
	await shot(page, "arena-resultado");
	await button(dialog, "Nueva comparación").click();
	await start.click();
	await tree.getByText("2 en curso").waitFor();
	await button(dialog, "Detener comparación").click();
	await dialog.getByText("Comparación detenida.").waitFor();
	assert.equal(await tree.count(), 0);
}

async function exercise(page, dialog, shot) {
	await page.getByRole("button", { name: /· IDE$/ }).click();
	await page.getByText("README.md", { exact: true }).click();
	const editor = page.locator(".cm-content");
	await editor.click();
	await page.keyboard.press("Control+End");
	await page.keyboard.type("nota");
	await page.keyboard.press("Control+Backquote");
	await page.waitForFunction(() => !!window.qa.output);
	await page.evaluate(() => {
		window.qa.output("\r\nError TS2304: falta precio\r\n");
	});
	await button(page, label).click();
	await button(dialog, "Nueva tarea").click();
	await dialog.getByLabel("Intención").fill("Revisar el cálculo del pedido");
	await dialog.getByText(/Error TS2304/).waitFor();
	await dialog.getByText(/Ediciones recientes/).waitFor();
	await shot(page, "workspace-handoff");
	await button(dialog, "Crear tarea aislada").click();
	await button(dialog, "Pasar a revisión").waitFor({ timeout: 20000 });
	await button(dialog, "Pasar a revisión").click();
	await dialog.getByText("Para revisar", { exact: true }).waitFor();
	await shot(page, "workspace-inbox");
	await button(dialog, "Archivar").click();
	await dialog.getByText("No hay tareas activas").waitFor();
	await button(dialog, "Archivadas").click();
	await button(dialog, "Reabrir").click();
	await dialog.getByText("No hay tareas archivadas").waitFor();
	await button(dialog, "Activas").click();
	await button(dialog, "Abrir en el editor").waitFor();
	const task = await page.evaluate(
		() =>
			window.qa.calls.find(([, args]) => args.action?.kind === "create")[1]
				.action.handoff,
	);
	assert.equal(task.cursor.path, "README.md");
	assert.equal(task.cursor.column, 5);
	assert.equal(task.recent[0].path, task.cursor.path);
	assert.equal(task.terminalError, "Error TS2304: falta precio");
	await button(dialog, "Decisiones").click();
	await dialog
		.getByLabel("Qué descartaste")
		.fill("Redondear cada línea por separado");
	await dialog
		.getByLabel("Por qué")
		.fill("El total se desvía un centavo al aplicar el descuento.");
	await button(dialog, "Guardar decisión").click();
	await dialog.getByText("Redondear cada línea por separado").waitFor();
	await button(dialog, "Recargar decisiones").click();
	await dialog.getByText("Redondear cada línea por separado").waitFor();
	await shot(page, "workspace-decisions");
	await button(dialog, "Verificación").click();
	await button(dialog, "Activar").click();
	await button(dialog, "Detener").waitFor();
	await page.keyboard.press("Escape");
	await editor.click();
	await page.keyboard.press("Control+End");
	await page.keyboard.type(" nueva edición");
	await page.waitForFunction(() =>
		window.qa.calls.some(([, args]) => args.action?.kind === "shadow"),
	);
	await button(page, label).click();
	await dialog.getByText("Pasó", { exact: true }).waitFor({ timeout: 15000 });
	const shadow = await page.evaluate(() =>
		window.qa.calls.filter(([, args]) => args.action?.kind === "shadow"),
	);
	assert.equal(
		shadow.length,
		1,
		"La ráfaga de ediciones solo debe provocar una verificación",
	);
	assert.match(shadow[0][1].action.buffers[0].text, /nota nueva edición/);
	await shot(page, "workspace-shadow");
	await button(dialog, "Detener").click();
	await button(dialog, "Activar").waitFor();
	await button(dialog, "Pruebas").click();
	await dialog.getByText("Falló", { exact: true }).waitFor();
	await checkLayout(page);
	await button(dialog, "Arena local").click();
	await dialog.getByRole("heading", { name: "Arena local" }).waitFor();
	await dialog
		.getByLabel("Objetivo común")
		.fill("Corregir el ejemplo del pedido");
	const compare = button(dialog, "Comparar propuestas");
	const second = dialog.getByLabel("Propuesta B");
	await second.selectOption("claude-code");
	assert.ok(await compare.isDisabled());
	await second.selectOption("codex");
	await checkLayout(page);
	await shot(page, "workspace-arena");
	await compare.click();
	await dialog.getByText("Los proveedores están fuera de la prueba.").waitFor();
	const pair = await page.evaluate(
		() =>
			window.qa.calls.find(([, args]) => args.action?.kind === "arena")[1]
				.action.request,
	);
	assert.equal(pair.path, "README.md");
	assert.equal(pair.budget, 3);
	assert.equal(pair.handoff.terminalError, null);
	assert.deepEqual(pair.handoff.recent, []);
	assert.deepEqual(pair.providers, ["claude-code", "codex"]);
	assert.doesNotMatch(JSON.stringify(pair), /nota nueva edición|TS2304/);
	await arenaProgress(page, dialog, shot);
	await button(dialog, "Cerrar herramientas").click();
	assert.match(await editor.innerText(), /nota nueva edición/);
	await page.evaluate(() => {
		window.qa.output("\r\nERROR: Bearer private\r\n");
	});
	await button(page, label).click();
	await button(dialog, "Bandeja").click();
	await button(dialog, "Nueva tarea").click();
	assert.doesNotMatch(
		await dialog.locator("form:visible").innerText(),
		/private|TS2304/,
	);
	assert.match(await dialog.locator(".ws-task").innerText(), /TS2304/);
	await button(dialog, "Cancelar tarea").click();
	const warning = page.waitForEvent("dialog");
	const openTask = button(dialog, "Abrir en el editor").click();
	const guard = await warning;
	assert.match(guard.message(), /sin guardar/);
	await guard.dismiss();
	await openTask;
	assert.equal(
		await page.evaluate(() =>
			window.qa.calls.some(([n]) => n === "workspace_select"),
		),
		false,
	);
	assert.match(await editor.innerText(), /nota nueva edición/);
	await page.keyboard.press("Escape");
}

async function commands(page) {
	await page.setViewportSize({ width: 1280, height: 760 });
	await page.locator(".resume button").first().click();
	await page.locator(".said").last().waitFor();
	await page.evaluate(() => {
		const blocks = [
			{ kind: "open", target: "src/refund.ts:4" },
			{ kind: "mode", mode: "ide" },
			{ kind: "terminal" },
			{ kind: "terminal", stdin: "whoami" },
			{ kind: "verify", check: "lint" },
		].map((command) =>
			["```covalos", JSON.stringify({ version: 1, command }), "```"].join("\n"),
		);
		window.qa.emit({
			type: "message",
			thread: "t1",
			message: {
				seq: 90,
				role: "agent",
				body: blocks.join("\n\n"),
				path: null,
			},
		});
	});
	const cards = page.locator(".ws-command");
	await cards.first().waitFor();
	assert.equal(await cards.count(), 4);
	assert.equal(
		await page.evaluate(() =>
			window.qa.calls.some(
				([n, args]) => n === "terminal_open" || args.action?.kind === "resolve",
			),
		),
		false,
	);
	await button(page, "Abrir src/refund.ts:4").click();
	await page.locator(".cm-content").waitFor();
	await page.getByText("Lín. 4, col. 1").waitFor();
	await button(cards, "Abrir terminal").click();
	await page.waitForFunction(() =>
		window.qa.calls.some(([n]) => n === "terminal_open"),
	);
	await button(cards, "Abrir terminal").click();
	assert.equal(
		await page.evaluate(
			() => window.qa.calls.filter(([n]) => n === "terminal_open").length,
		),
		1,
	);
	await button(page, "Verificar · Lint").click();
	await cards.getByText("No disponible").waitFor();
	await button(page, "Cambiar a IDE").click();
	await page.locator('.main[data-mode="ide"]').waitFor();
	assert.equal(
		await page.evaluate(() =>
			window.qa.calls.some(([n]) => n === "terminal_write"),
		),
		false,
	);
}

async function transports({ open, shot, fits }) {
	const additionalProviders = [
		{ key: "opencode", label: "OpenCode", ready: true },
		{ key: "terminal", label: "CLI de terminal", ready: true },
	];
	for (const { key, label } of additionalProviders) {
		const { page, errors } = await open(1024, 690, {
			still: true,
			additionalProviders,
			prefs: { edits: true, budget: "3" },
		});
		try {
			await page.locator(".model-button").click();
			await button(page, label).click();
			await page.locator(".ws-plain").waitFor();
			assert.equal(await page.getByLabel("Buscar modelos").isVisible(), false);
			assert.ok(await button(page, "Puede editar").isDisabled());
			assert.equal(
				await button(page, "Solo leer").getAttribute("aria-pressed"),
				"true",
			);
			assert.equal(await page.getByLabel("Tarea para Luma").count(), 1);
			await fits(page, key);
			await shot(page, `workspace-${key}`);
			await page.keyboard.press("Escape");
			const draft = page.getByLabel("Tarea para Luma");
			await draft.fill("Explicá el error");
			const picture = await page.evaluate(async () => {
				const canvas = new OffscreenCanvas(2, 2);
				canvas.getContext("2d").fillRect(0, 0, 2, 2);
				const blob = await canvas.convertToBlob();
				return [...new Uint8Array(await blob.arrayBuffer())];
			});
			await page.locator('.composer input[type="file"]').setInputFiles([
				{
					name: "prueba.png",
					mimeType: "image/png",
					buffer: Buffer.from(picture),
				},
			]);
			const remove = button(page, "Quitar prueba.png");
			await remove.waitFor();
			await button(page, "Enviar").click();
			await page
				.getByText(/Quitá las imágenes/)
				.first()
				.waitFor();
			assert.equal(
				await page.evaluate(() =>
					window.qa.calls.some(([name]) => name === "turn_start"),
				),
				false,
			);
			assert.equal(await draft.inputValue(), "Explicá el error");
			await button(page, "Cerrar aviso").click();
			await remove.click();
			await button(page, "Enviar").click();
			await page.waitForFunction(() =>
				window.qa.calls.some(([n]) => n === "turn_start"),
			);
			const state = await page.evaluate((provider) => {
				const calls = window.qa.calls;
				return {
					task: calls.find(([n]) => n === "turn_start")[1].task,
					edits: JSON.parse(localStorage.getItem("covalos.ui.1")).edits,
					queried: calls.some(
						([n, args]) =>
							(n === "models_list" || n === "usage_quota") &&
							args.provider === provider,
					),
				};
			}, key);
			assert.deepEqual(state, {
				task: {
					provider: key,
					prompt: "Explicá el error",
					guide: {
						profile: "balanced",
						skills: ["debug"],
						map: false,
						facts: [],
						inputLimit: 0,
						turnMinutes: 0,
					},
					images: [],
					model: null,
					effort: null,
					budget: null,
					edits: false,
					title: "Explicá el error",
					fork: null,
					brief: true,
					hints: true,
					compact: false,
					ask: false,
				},
				edits: true,
				queried: false,
			});
			assert.deepEqual(errors, []);
		} finally {
			await page.close();
		}
	}
}

export async function workspaceUI({ open, shot, fits }) {
	await transports({ open, shot, fits });
	for (const [plan, theme, width, height] of [
		["core", "light", 700, 460],
		["plus", "dim", 1024, 690],
		["pro", "dark", 1280, 760],
		["enterprise", "light", 700, 460],
	]) {
		const backend = await host(plan);
		const { page, errors } = await open(width, height, {
			still: true,
			ready: false,
			prefs: { theme, text: "large", budget: "3" },
		});
		try {
			await page.locator(".ws-trigger").waitFor();
			const result = await backend.call({ kind: "catalog" });
			assert.equal(result.Ok.catalog.plan, plan);
			const features = result.Ok.catalog.features;
			assert.deepEqual(
				features
					.filter((f) => f.availability === "experimentalContract")
					.map((f) => f.key)
					.sort(),
				["causalGraph", "lineProvenance", "orgLeases", "policyDryRun"],
			);
			assert.deepEqual(
				features
					.filter((f) => f.availability === "standardContract")
					.map((f) => f.key)
					.sort(),
				["identityAudit", "privateMarketplaceSync"],
			);
			assert.ok(
				features
					.filter((f) => f.availability !== "local")
					.every((f) => !f.enabled && f.included === (plan === "enterprise")),
			);
			await attach(page, backend);
			const migration = await page.evaluate(() => {
				const p = JSON.parse(localStorage.getItem("covalos.ui.1"));
				return [p.codeSize, p.termSize, document.documentElement.dataset.theme];
			});
			assert.deepEqual(migration, [15, 15, theme]);
			const dialog = page.getByRole("dialog", { name: label });
			if (plan === "pro") await exercise(page, dialog, shot);
			await button(page, label).click();
			await dialog.locator(".ws-body").waitFor();
			assert.equal(
				await dialog.locator(".ws-sections button").count(),
				plan === "core" ? 0 : plan === "plus" ? 3 : 4,
			);
			await checkLayout(page);
			await fits(page, plan);
			await shot(page, `workspace-${plan}-${theme}`);
			if (plan !== "core") await button(dialog, "Verificación").click();
			await checkLayout(page);
			if (plan !== "core") {
				await button(dialog, "Decisiones").click();
				await dialog.getByLabel("Qué descartaste").waitFor();
				await checkLayout(page);
				await shot(page, `workspace-${plan}-decisions`);
			}
			await page.keyboard.press("Escape");
			if (plan === "core") await commands(page);
			if (plan === "plus") {
				await button(page, label).click();
				await button(dialog, "Bandeja").click();
				await button(dialog, "Nueva tarea").click();
				await dialog.getByLabel("Intención").fill("Revisar sin proveedor");
				await button(dialog, "Crear tarea aislada").click();
				await button(dialog, "Abrir en el editor").click({ timeout: 20000 });
				await page.waitForFunction(() =>
					window.qa.calls.some(([n]) => n === "workspace_select"),
				);
				await dialog.waitFor({ state: "hidden" });
				assert.ok(
					await page.evaluate(
						() => !window.qa.calls.some(([n]) => n === "turn_start"),
					),
				);
			}
			assert.deepEqual(errors, []);
		} catch (e) {
			await shot(page, `workspace-fail-${plan}`);
			throw e;
		} finally {
			await page.close();
			await backend.close();
		}
	}
}
