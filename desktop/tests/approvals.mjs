import assert from "node:assert/strict";

const additionalProviders = [
	{ key: "opencode", label: "OpenCode", ready: true },
	{ key: "terminal", label: "CLI de terminal", ready: true },
];
const control = (page, name) => page.getByRole("button", { name, exact: true });
const status = (thread, status) => ({ type: "status", thread, status });

async function modes({ open, shot, fits, emit }) {
	for (const [index, provider] of [
		"claude-code",
		"codex",
		"opencode",
		"terminal",
	].entries()) {
		const { page, errors } = await open(index % 2 ? 700 : 1050, 660, {
			still: true,
			codex: true,
			additionalProviders,
			prefs: {
				provider,
				edits: true,
				tidyAgent: true,
				finalLine: true,
				theme: ["dark", "light", "dim", "dark"][index],
			},
		});
		try {
			const models = page.locator(".model-button");
			const pressed = async (name) =>
				assert.equal(
					await control(page, name).getAttribute("aria-pressed"),
					"true",
					`${provider} / ${name}`,
				);
			await models.click();
			await pressed(index > 1 ? "Solo leer" : "Puede editar");
			await control(page, "Aprobar").click();
			await pressed("Aprobar");
			await fits(page, `Aprobar ${provider}`);
			if (index === 1 || index === 2) await shot(page, `aprobar-${provider}`);
			await page.reload();
			await models.click();
			await pressed("Aprobar");
			await page.keyboard.press("Escape");
			const draft = page.locator(".composer textarea");
			await draft.fill("Cambiá el título del README");
			await control(page, "Enviar").click();
			await page.waitForFunction(() =>
				window.qa.sent?.prompt.includes("Cambiá"),
			);
			const task = await page.evaluate(() => window.qa.sent);
			assert.equal(task.provider, provider);
			assert.equal(task.edits, true);
			assert.equal(task.approve, true);
			assert.equal(task.guide.tidy, undefined);
			await emit(page, {
				type: "permission",
				thread: "t9",
				request: {
					id: "choice",
					tool: "Edit",
					paths: ["README.md"],
					detail: JSON.stringify({
						file_path: "README.md",
						old_string: "Tienda",
						new_string: "Catálogo",
					}),
				},
			});
			const card = page.locator(".permission");
			await card.getByText("Editar archivo").waitFor();
			await card
				.locator(":scope > pre")
				.getByText(/Antes[\s\S]*Tienda[\s\S]*Después[\s\S]*Catálogo/)
				.waitFor();
			await control(page, "Permitir una vez").click();
			await card.waitFor({ state: "detached" });
			await emit(page, status("t9", "done"));
			await models.click();
			await control(page, "Solo leer").click();
			await pressed("Solo leer");
			await page.keyboard.press("Escape");
			await draft.fill("Corregí el título");
			await control(page, "Enviar").click();
			await page.waitForFunction(() =>
				window.qa.sent?.prompt.includes("Corregí"),
			);
			const read = await page.evaluate(() => window.qa.sent);
			assert.equal(read.edits, false);
			assert.ok(!read.approve);
			assert.deepEqual(errors, []);
		} finally {
			await page.close();
		}
	}
}

async function questions({ open, shot, emit, fits }) {
	const { page, errors } = await open(1000, 710, { codex: true, still: true });
	await page.evaluate(() => {
		window.qa.messages.t2 = [["user", "Agregá una prueba para el descuento."]];
	});
	const ask = (id) => ({
		type: "permission",
		thread: "t2",
		request: {
			id,
			tool: "Pregunta",
			detail: "",
			questions: [
				{
					text: "¿Qué secciones?",
					options: ["Ventas", "Envíos"],
					descriptions: ["Con totales", "Con seguimiento"],
					multiple: true,
				},
				{
					text: "¿Qué título?",
					options: [],
					descriptions: [],
					multiple: false,
				},
			],
		},
	});
	try {
		const task = page.locator(".task").filter({ hasText: "Agregar prueba" });
		await page
			.locator(".task")
			.filter({ hasText: "Corregir el total" })
			.click();
		const draft = page.locator(".composer textarea");
		await draft.fill("Conservar este borrador");
		await emit(page, status("t2", "running"), ask("live"));
		await task.getByText("Esperando respuesta").waitFor();
		await page
			.locator(".toast-open")
			.getByText(/Responder/)
			.waitFor();
		assert.equal(
			await draft.evaluate((el) => el === document.activeElement),
			true,
		);
		assert.equal(await page.locator(".permission").count(), 0);
		await page.keyboard.press("Control+,");
		await page.locator("dialog.settings[open]").waitFor();
		await emit(page, {
			type: "permission",
			thread: "t1",
			request: { id: "cmd", tool: "ejecutar un comando", detail: "npm test" },
		});
		await page.locator("dialog.settings .permission").waitFor();
		await control(page, "Rechazar").click();
		await page.locator("dialog.settings .toast-open").click();
		const form = page.locator(".questions");
		await form.getByText("¿Qué secciones?").waitFor();
		const send = control(page, "Responder");
		assert.equal(await send.isDisabled(), true);
		await form.getByText("Ventas").click();
		await form.getByText("Envíos").click();
		await form.getByRole("textbox", { name: /Qué título/ }).fill("Balance");
		await page
			.locator(".task")
			.filter({ hasText: "Corregir el total" })
			.click();
		await form.waitFor({ state: "detached" });
		await task.click();
		assert.equal(
			await form.getByRole("textbox", { name: /Qué título/ }).inputValue(),
			"Balance",
		);
		assert.equal(await form.locator('[aria-pressed="true"]').count(), 2);
		assert.equal(await page.locator(".working").count(), 0);
		await fits(page, "Preguntas del turno");
		await shot(page, "pregunta-activa");
		await send.click();
		await form.waitFor({ state: "detached" });
		await task.getByText(/Trabajando/).waitFor();
		const result = await page.evaluate(() =>
			window.qa.calls.filter(
				([n]) => n === "permission_answer" || n === "turn_start",
			),
		);
		assert.deepEqual(result, [
			[
				"permission_answer",
				{ epoch: 1, thread: "t1", id: "cmd", allow: false },
			],
			[
				"permission_answer",
				{
					epoch: 1,
					thread: "t2",
					id: "live",
					allow: true,
					answers: [["Ventas", "Envíos"], ["Balance"]],
				},
			],
		]);
		await emit(page, ask("omit"));
		assert.equal(
			await form.getByRole("textbox", { name: /Qué título/ }).inputValue(),
			"",
		);
		await control(page, "Omitir").click();
		await form.waitFor({ state: "detached" });
		assert.deepEqual(
			await page.evaluate(
				() => window.qa.calls.findLast(([n]) => n === "permission_answer")[1],
			),
			{ epoch: 1, thread: "t2", id: "omit", allow: false },
		);
		// At this width the editor sheet covers even the selected chat.
		await control(page, "Code · IDE").click();
		await page.getByText("README.md", { exact: true }).click();
		await page.locator(".cm-content").waitFor();
		await control(page, "Chat · ADE").click();
		await page.locator(".chat").waitFor({ state: "hidden" });
		await emit(page, ask("covered"));
		await page
			.locator(".toast-open")
			.getByText(/Responder/)
			.click();
		await form.getByText("¿Qué secciones?").waitFor();
		await control(page, "Omitir").click();
		await form.waitFor({ state: "detached" });
		await page
			.locator(".task")
			.filter({ hasText: "Corregir el total" })
			.click();
		assert.equal(await draft.inputValue(), "Conservar este borrador");
		await emit(page, ask("stop"));
		await page.locator(".toast-open").waitFor();
		await emit(page, status("t2", "stopped"));
		await page.locator(".toast-open").waitFor({ state: "detached" });
		assert.equal(
			await page.evaluate(() =>
				JSON.stringify(localStorage).includes("Balance"),
			),
			false,
		);
		assert.deepEqual(errors, []);
	} finally {
		await page.close();
	}
}

async function unsaved({ open, emit, shot, fits }) {
	const { page, errors } = await open(1100, 735, { still: true });
	try {
		await control(page, "Code · IDE").click();
		await page.getByText("README.md", { exact: true }).click();
		const editor = page.locator(".cm-content");
		await editor.click();
		await page.keyboard.press("Control+End");
		await page.keyboard.type("borrador local");
		await page.getByText("sin guardar").first().waitFor();
		const request = (id, paths) => ({
			type: "permission",
			thread: "t2",
			request: {
				id,
				tool: "cambiar archivos",
				paths,
				detail: paths
					.map((path) => `Editar ${path}\n@@ -1 +1 @@\n-Tienda\n+Catálogo`)
					.join("\n"),
			},
		});
		await emit(
			page,
			status("t2", "running"),
			request("conflict", ["src/order.ts", "README.md"]),
			request("other", ["src/order.ts"]),
		);
		const card = page.locator(".permission");
		await card.getByText(/Guardá o descartá/).waitFor();
		assert.ok(await control(page, "Permitir una vez").isDisabled());
		await fits(page, "Cambios locales");
		await shot(page, "aprobar-conflicto");
		await control(page, "Rechazar").click();
		await card.getByText(/Guardá o descartá/).waitFor({ state: "detached" });
		await control(page, "Permitir una vez").click();
		await card.waitFor({ state: "detached" });
		assert.ok(
			await editor.evaluate((el) => el.contains(document.activeElement)),
		);
		await page.keyboard.type(" intacto");
		assert.ok((await editor.textContent()).includes("borrador local intacto"));
		assert.deepEqual(
			await page.evaluate(() =>
				window.qa.calls
					.filter(([n]) => n === "permission_answer")
					.map(([, a]) => [a.id, a.allow]),
			),
			[
				["conflict", false],
				["other", true],
			],
		);
		assert.deepEqual(errors, []);
	} finally {
		await page.close();
	}
}

export async function approvalsUI(ctx) {
	await modes(ctx);
	await questions(ctx);
	await unsaved(ctx);
}
