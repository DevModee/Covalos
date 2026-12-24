// The greeting, the starting message, branches, what comes next and GitHub.
import assert from "node:assert/strict";

export async function extrasUI({ open, shot, fits, emit }) {
	const { page, errors } = await open(1280, 760);
	const button = (name, within = page) =>
		within.getByRole("button", { name, exact: true });
	const box = page.getByLabel("Tarea para Luma");
	const sent = () => page.evaluate(() => window.qa.sent);
	const said = (role, body, seq, thread = "t1", path = null) =>
		emit(page, {
			type: "message",
			thread,
			message: { seq, role, body, path },
		});
	const status = (value, thread = "t1") =>
		emit(page, { type: "status", thread, status: value });

	// It opens in Chat with Luma, whatever was open last time.
	await page.getByRole("heading", { name: /^¡Buen/ }).waitFor();
	assert.equal(await page.locator(".main").getAttribute("data-mode"), "ade");
	await shot(page, "extras-hello");
	await page.locator(".task img.face, .project img.face").first().waitFor();

	// The starting message is written in every new conversation, and one project can differ.
	await button("Ajustes").click();
	await page
		.locator(".settings-nav")
		.getByRole("button", { name: "Conversación" })
		.click();
	const all = page.getByLabel("Mensaje inicial de todos los proyectos");
	await all.scrollIntoViewIfNeeded();
	await all.fill("Leé AGENTS.md y las skills.");
	await button("Otro").click();
	await page
		.getByLabel("Mensaje inicial de tienda")
		.fill("Leé las reglas de la tienda.");
	await page.waitForTimeout(300);
	await shot(page, "extras-starter-settings");
	await page.locator(".settings-bar").getByLabel("Cerrar").click();
	assert.equal(await box.inputValue(), "Leé las reglas de la tienda.");
	await shot(page, "extras-starter");
	await button("Quitar el mensaje inicial de este chat").click();
	assert.equal(await box.inputValue(), "");
	await page.locator(".task").filter({ hasText: "Corregir el total" }).click();
	assert.equal(await box.inputValue(), "", "an old conversation stays clean");
	await page.locator(".finder").getByLabel("Nueva tarea").click();
	assert.equal(await box.inputValue(), "Leé las reglas de la tienda.");
	await box.press("End");
	await box.pressSequentially(" Sumá cupones");
	await box.press("Enter");
	await page.waitForFunction(() => window.qa.sent);
	let task = await sent();
	assert.equal(task.title, "Sumá cupones", "the name is the subject");
	assert.ok(task.brief && task.hints && task.fork === null && !task.compact);
	await status("done", "t9");

	// The next step comes from the answer, and Tab writes it.
	await page
		.locator(".task")
		.filter({ hasText: "Corregir el total" })
		.first()
		.click();
	await page.locator(".messages .asked").first().waitFor();
	// Without a proposal it names what was left undone, and never repeats what was asked.
	const hint = (text) =>
		page.waitForFunction(
			(t) => document.querySelector("textarea")?.placeholder === t,
			text,
			{ timeout: 4000 },
		);
	await said("user", "Corregí el redondeo", 880);
	await said("tool", "Edit\nsrc/refund.ts", 881, "t1", "src/refund.ts");
	await said("agent", "Listo.\n\nSigue: Corregí el redondeo.", 882);
	await hint("Comprobá que refund.ts funcione y corregí lo que falle");
	await said("tool", "Bash\nnpm test", 883);
	// A check was already run. Do not propose a generic paid follow-up.
	await hint("Seguí con la tarea");
	await said("user", "¿Por qué falla?", 901);
	await said(
		"agent",
		"Redondea antes de sumar.\n\nRecordar: los importes van en centavos\nSigue: Agregá una prueba con dos cupones",
		902,
	);
	await said("usage", "150000\n900\n20000\n152000\n200000", 903);
	assert.equal(await page.getByText("Sigue:").count(), 0);
	assert.equal(
		await box.getAttribute("placeholder"),
		"Agregá una prueba con dos cupones",
	);
	await page.waitForTimeout(350);
	await shot(page, "extras-next");
	await button("Recordar").click();
	await page.getByText("En la memoria").waitFor();
	await box.press("Tab");
	assert.equal(await box.inputValue(), "Agregá una prueba con dos cupones");
	// A heavy conversation goes on with the essentials, and it can be refused.
	const lean = page.locator('[data-kind="lean"]');
	assert.match(await lean.innerText(), /Compacta al enviar/);
	await lean.getByRole("button").click();
	assert.match(await lean.innerText(), /Compactar con este mensaje/);
	await lean.getByRole("button").click();
	await box.press("Enter");
	await page.waitForFunction(() => window.qa.sent.thread === "t1");
	assert.equal((await sent()).compact, true);

	// While it works, a branch asks apart and only reads.
	await status("running");
	await box.fill("¿Qué es un cupón?");
	await button("Bifurcar la conversación").click();
	await page.getByRole("heading", { name: "Preguntá aparte" }).waitFor();
	assert.equal(await box.inputValue(), "¿Qué es un cupón?");
	await page.getByText("Solo lee mientras la otra trabaja").waitFor();
	await page.waitForTimeout(350);
	await shot(page, "extras-branch");
	await box.press("Enter");
	await page.waitForFunction(() => window.qa.sent.fork === "t1");
	task = await sent();
	assert.ok(task.thread === null && task.edits === false);
	const tabs = page.getByRole("tablist", { name: "Ramas de la conversación" });
	await tabs.getByRole("tab", { name: "¿Qué es un cupón?" }).waitFor();
	await status("done", "f1");
	await shot(page, "extras-family");
	await tabs.getByRole("tab", { name: "Principal" }).click();
	assert.ok(
		(await page.locator(".messages").innerText()).includes(
			"precio por cantidad",
		),
	);
	await status("done");
	await fits(page, "branches");

	// Pull requests go to Luma or to the browser.
	await button("Pull requests").click();
	await page.getByText("Redondear al final").waitFor();
	await page.waitForTimeout(300);
	await shot(page, "extras-github");
	await button("Abrir #12 en el navegador").click();
	assert.equal(await page.evaluate(() => window.qa.opened), 12);
	await page.getByText("Redondear al final").click();
	await page.locator(".quote").filter({ hasText: "PR #12" }).waitFor();

	// Asking first: the questions become options, and the answers go in one message.
	await button("Preguntar antes de hacer").click();
	await box.fill("Agregá cupones");
	await box.press("Enter");
	await page.waitForFunction(() => window.qa.sent.ask === true);
	const thread = (await sent()).thread ?? "t1";
	await said(
		"agent",
		"Pregunta: ¿Quién puede usar un cupón? | Cualquiera, una vez | Solo clientes con cuenta\nPregunta: ¿Qué pasa si venció? | Avisar y cobrar normal | Ocultarlo",
		950,
		thread,
	);
	await status("done", thread);
	const form = page.locator(".questions");
	await form.getByRole("button", { name: "Solo clientes con cuenta" }).click();
	await page.waitForTimeout(350);
	await shot(page, "extras-questions");
	await fits(page, "questions");
	assert.equal(await page.getByText("Pregunta:").count(), 0);
	await form.getByRole("button", { name: "Hacerlo" }).click();
	await page.waitForFunction(() => window.qa.sent.ask === false);
	assert.equal(
		(await sent()).prompt,
		"Hacelo completo con esto:\n- ¿Quién puede usar un cupón? Solo clientes con cuenta\n- ¿Qué pasa si venció? Avisar y cobrar normal",
	);
	await status("done", thread);
	await button("Preguntar antes de hacer").click();

	await page.setViewportSize({ width: 700, height: 460 });
	await fits(page, "extras, small window");
	assert.deepEqual(errors, []);
	await page.close();
}
