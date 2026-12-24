import assert from "node:assert/strict";

export async function attentionUI({ open, shot, emit, fits }) {
	const { page, errors } = await open(1050, 690, { still: true });
	const button = (name) => page.getByRole("button", { name, exact: true });
	const status = (thread, status) => ({ type: "status", thread, status });
	const permit = (thread, id) => ({
		type: "permission",
		thread,
		request: { id, tool: "Bash", detail: `npm test -- ${id}` },
	});
	try {
		await page
			.locator(".task")
			.filter({ hasText: "Corregir el total" })
			.click();
		const composer = page.locator(".composer textarea");
		await composer.fill("Borrador en el primer chat");
		await emit(page, status("t2", "running"));
		const task = page.locator(".task").filter({ hasText: "Agregar prueba" });
		await task.getByText(/Trabajando/).waitFor();
		await task.locator("time").getByText(/ s/).waitFor();
		await emit(page, permit("t2", "first"), permit("t2", "second"));
		await task.getByText("Esperando aprobación").waitFor();
		const card = page.locator(".permission");
		await card.getByText(/1 de 2/).waitFor();
		assert.equal(
			await composer.evaluate((el) => el === document.activeElement),
			true,
		);
		await fits(page, "Permiso global");
		await shot(page, "permiso-global");
		await card.locator(".permission-tool").click();
		assert.ok(await button("Permitir una vez").isDisabled());
		await card.locator(".permission-tool").click();
		await button("Permitir una vez").click();
		await card.getByText(/npm test -- second/).waitFor();
		await button("Rechazar").click();
		await card.waitFor({ state: "detached" });
		assert.equal(await composer.inputValue(), "Borrador en el primer chat");
		assert.equal(
			await composer.evaluate((el) => el === document.activeElement),
			true,
		);
		assert.deepEqual(
			await page.evaluate(() =>
				window.qa.calls
					.filter(([n]) => n === "permission_answer")
					.map(([, a]) => a),
			),
			[
				{ epoch: 1, thread: "t2", id: "first", allow: true },
				{ epoch: 1, thread: "t2", id: "second", allow: false },
			],
		);
		await button("Code · IDE").click();
		await page.keyboard.press("Control+,");
		await page.locator("dialog.settings[open]").waitFor();
		await emit(page, permit("t2", "modal"));
		await page.locator("dialog.settings .permission").waitFor();
		await button("Rechazar").click();
		await card.waitFor({ state: "detached" });
		await button("Cerrar").click();
		await emit(page, permit("t2", "editor"));
		await card.waitFor();
		await shot(page, "permiso-editor");
		await emit(page, { type: "permissionEnd", thread: "t2", id: "editor" });
		await card.waitFor({ state: "detached" });
		const body = "Pregunta: ¿Qué variante? | Simple | Completa";
		await page.evaluate(
			(body) => window.qa.messages.t2.push(["agent", body]),
			body,
		);
		await emit(
			page,
			{
				type: "message",
				thread: "t2",
				message: { role: "agent", body, path: null, seq: 3 },
			},
			status("t2", "done"),
		);
		await page
			.locator(".toast-open")
			.getByText(/Esperando respuesta/)
			.waitFor();
		await button("Chat · ADE").click();
		await task.getByText("Esperando respuesta").waitFor();
		await emit(page, status("o1", "done"));
		await page.keyboard.press("Control+,");
		await page
			.locator("dialog.settings .toast-open")
			.getByText(/Esperando respuesta/)
			.waitFor();
		await page.locator(".toast-open").click();
		await page.locator("dialog.settings").waitFor({ state: "detached" });
		await button("Hacerlo").click();
		await page.waitForFunction(() => window.qa.sent?.thread === "t2");
		await task.getByText(/Trabajando/).waitFor();
		await emit(page, status("t2", "done"));
		assert.equal(await task.getByText("Esperando respuesta").count(), 0);
		await emit(
			page,
			status("t2", "running"),
			{
				type: "message",
				thread: "t2",
				message: { role: "agent", body, path: null, seq: 5 },
			},
			{
				type: "message",
				thread: "t2",
				message: {
					role: "agent",
					body: "Ya quedó resuelto.",
					path: null,
					seq: 6,
				},
			},
			status("t2", "done"),
		);
		assert.equal(await task.getByText("Esperando respuesta").count(), 0);
		assert.equal(await button("Hacerlo").count(), 0);
		assert.deepEqual(errors, []);
	} finally {
		await page.close();
	}
}
