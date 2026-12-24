// The five pieces taken from the design references.
import assert from "node:assert/strict";

export async function refsUI({ open, shot, fits }) {
	const { page, errors } = await open(1280, 760);
	const button = (name, within = page) =>
		within.getByRole("button", { name, exact: true });
	const stored = (key) =>
		page.evaluate((k) => JSON.parse(localStorage.getItem(k)), key);
	await page.evaluate(() => {
		window.qa.updates = [
			{ tool: "codex", current: "0.179.0", latest: "0.180.0" },
		];
	});

	// Active tasks stay together. The other tasks are grouped by project.
	await page.locator(".tasks h2").filter({ hasText: "En curso" }).waitFor();
	await page
		.locator(".task")
		.filter({ hasText: "Barra Norte" })
		.getByText(/Trabajando/)
		.waitFor();
	const groups = page.locator(".project-group h2 button > span:first-of-type");
	await groups.first().waitFor();
	assert.deepEqual(await groups.allInnerTexts(), ["tienda", "estudio-web"]);

	// Chat and Code, with the name in view.
	const modes = page.locator("header .modes button");
	assert.deepEqual(await modes.allInnerTexts(), ["Chat", "Code"]);
	await button("Code · IDE").click();
	await button("Chat · ADE").click();

	// Pointing at a mark shows the message and keeps it marked.
	await page.locator(".project-group .task").first().click();
	await page.locator(".rail button").first().hover();
	const peek = page.locator(".rail-peek");
	await peek.waitFor();
	assert.match(await peek.innerText(), /El total ignora/);
	await button("Marcar mensaje").click();
	assert.equal((await stored("covalos.marks.1")).t1.length, 1);
	assert.equal(
		await page.locator('.rail [data-kept="true"]').count(),
		1,
		"the mark stays lit",
	);
	await page.waitForTimeout(450);
	await shot(page, "refs-rail");

	// A new version is offered without covering anything, and only a click updates it.
	const card = page.locator(".updates");
	const offer = page.locator(".updates-button");
	await offer.waitFor({ timeout: 12000 });
	assert.equal(await card.isVisible(), false);
	await offer.click();
	assert.match(await card.innerText(), /0\.179\.0 → 0\.180\.0/);
	assert.equal(await page.evaluate(() => window.qa.updated), undefined);
	await fits(page, "updates");
	await shot(page, "refs-update");
	await page.setViewportSize({ width: 700, height: 460 });
	await fits(page, "updates, small window");
	const edge = await card.boundingBox();
	assert.ok(edge.x >= 0 && edge.x + edge.width <= 700, "the card fits");
	await shot(page, "refs-update-700");
	await page.setViewportSize({ width: 1280, height: 760 });
	await button("Actualizar Codex", card).click();
	// Good news is not an error, and it leaves by itself.
	await card.getByText("Codex quedó en la versión").waitFor();
	assert.equal(await page.evaluate(() => window.qa.updated), "codex");
	assert.equal(await page.locator(".notice[role=alert]").count(), 0);
	await shot(page, "refs-updated");
	await card.waitFor({ state: "detached", timeout: 9000 });

	// A project from a folder, with its own mark.
	await page
		.getByRole("navigation", { name: "Principal" })
		.getByRole("button", { name: "Crear un proyecto" })
		.click();
	const dialog = page.getByRole("dialog", { name: "Crear un proyecto" });
	const create = button("Crear proyecto", dialog);
	assert.equal(await create.isDisabled(), true, "needs a folder");
	await dialog.getByLabel("Nombre del proyecto").fill("Mi panel");
	await button("Elegir ícono", dialog).click();
	await button("Color #3b9cff", dialog).click();
	await button("Terminal", dialog).click();
	assert.equal(
		await button("Terminal", dialog).getAttribute("aria-pressed"),
		"true",
	);
	await page.waitForTimeout(450);
	await shot(page, "refs-new-icons");
	await page.keyboard.press("Escape");
	assert.equal(await dialog.count(), 1, "the first Escape closes the picker");
	await button("Elegir carpeta", dialog).click();
	await shot(page, "refs-new-folder");

	// From GitHub: account, repository, destination.
	await button("GitHub", dialog).click();
	await button("estudio", dialog).click();
	await dialog.getByRole("button", { name: /sitio/ }).click();
	await dialog.getByLabel("Buscar repositorio").fill("nada");
	await dialog.getByText("No hay repositorios para mostrar.").waitFor();
	await dialog.getByLabel("Buscar repositorio").fill("");
	await shot(page, "refs-new-github");
	await fits(page, "new project");
	await button("Clonar y crear", dialog).click();
	await dialog.waitFor({ state: "detached" });
	const look = (await stored("covalos.projects.1")).nuevo;
	assert.deepEqual(look, {
		name: "Mi panel",
		face: { kind: "icon", value: "terminal", color: "#3b9cff" },
	});
	await page.getByRole("button", { name: "Mi panel" }).first().waitFor();
	assert.deepEqual(errors, []);
	await page.close();
}
