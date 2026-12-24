import assert from "node:assert/strict";

export async function marketplaceUI({ open, shot, fits }) {
	const key = "covalos.marketplace.1";
	{
		const { page, errors } = await open(960, 660, {
			still: true,
			prefs: { theme: "light", accent: "peach", contrast: true },
		});
		const root = () =>
			page.evaluate(() => {
				const el = document.documentElement;
				return [
					el.dataset.theme,
					el.dataset.accent,
					el.style.getPropertyValue("--accent"),
					el.dataset.contrast,
				];
			});
		await page.locator(".composer textarea").waitFor();
		assert.deepEqual(await root(), ["light", "peach", "", "true"]);
		await page.evaluate(
			(k) =>
				localStorage.setItem(
					k,
					JSON.stringify([
						{
							id: "covalos.noche",
							version: "1.0.0",
							enabled: true,
							grant: "appearance.colors",
						},
					]),
				),
			key,
		);
		await page.reload();
		await page.locator(".composer textarea").waitFor();
		assert.deepEqual(await root(), ["dark", "peach", "#9ed6ff", "true"]);
		assert.equal(
			await page.evaluate(() => JSON.parse(localStorage["covalos.ui.1"]).theme),
			"light",
		);
		await page.keyboard.press("Control+,");
		await page
			.locator(".settings-nav")
			.getByRole("button", { name: "Apariencia", exact: true })
			.click();
		await page
			.locator(".setting")
			.filter({
				has: page.locator(".setting-text > span", { hasText: /^Tema$/ }),
			})
			.getByRole("button", { name: "Oscuro", exact: true })
			.click();
		assert.deepEqual(await root(), ["dark", "peach", "", "true"]);
		assert.equal(
			await page.evaluate(
				(k) => JSON.parse(localStorage.getItem(k))[0].enabled,
				key,
			),
			false,
		);
		await page.reload();
		await page.locator(".composer textarea").waitFor();
		assert.deepEqual(await root(), ["dark", "peach", "", "true"]);
		assert.deepEqual(errors, []);
		await page.close();
	}
	for (const theme of ["light", "dim"]) {
		const { page, errors } = await open(700, 600, {
			still: true,
			prefs: { theme },
		});
		await page.locator(".composer textarea").waitFor();
		await page.keyboard.press("Control+,");
		await page
			.locator(".settings-nav")
			.getByRole("button", { name: "Marketplace", exact: true })
			.click();
		const list = page.locator(".market");
		await list.getByLabel("Buscar extensiones").fill("spotify");
		assert.equal(await list.locator("article").count(), 1);
		await list.getByText("Instalar", { exact: true }).click();
		await fits(page, `Marketplace ${theme}`);
		await shot(page, `marketplace-${theme}`);
		await page.reload();
		const player = page.locator(".spotify");
		await player.getByText("Abrí Spotify para Windows").waitFor();
		await fits(page, `Spotify ${theme}`);
		await shot(page, `spotify-${theme}`);
		assert.equal(await player.locator("button.icon").count(), 0);
		assert.deepEqual(errors, []);
		await page.close();
	}
	const skill = {
		id: "equipo.auditoria",
		kind: "skill",
		name: "Auditoría",
		version: "1.0.0",
		format: 1,
		summary: "Revisá cambios.",
		requires: "1.3.1",
		author: "Equipo",
		instructions: "Buscá cálculos duplicados.",
	};
	{
		const { page, errors } = await open(960, 660, { still: true });
		const button = (name) => page.getByRole("button", { name, exact: true });
		const store = async () => {
			await page.keyboard.press("Control+,");
			await page
				.locator(".settings-nav")
				.getByText("Marketplace", { exact: true })
				.click();
		};
		await page.locator(".composer textarea").waitFor();
		const count = () =>
			page.evaluate(
				() => window.qa.calls.filter(([n]) => n === "spotify_transport").length,
			);
		assert.equal(await count(), 0);
		await store();
		await fits(page, "Marketplace");
		await shot(page, "marketplace");
		// A link from the website opens the item and installs nothing by itself.
		await page.keyboard.press("Escape");
		await page.evaluate(() =>
			window.qa.emit({ type: "install", extension: "covalos.noche" }),
		);
		await page.getByRole("article", { name: "Noche azul" }).waitFor();
		assert.equal(await page.locator(".settings article").count(), 1);
		await button("Instalar").waitFor();
		await page.getByLabel("Buscar extensiones").fill("");
		await button("Plugins").click();
		await page.evaluate(() => {
			window.qa.track = {
				title: "Prueba de controles",
				artist: "Covalos",
				playing: true,
				duration: 200000,
				position: 65000,
				previous: true,
				toggle: true,
				next: false,
			};
		});
		await button("Instalar").click();
		await button("Cerrar").click();
		const widget = page.locator(".spotify");
		await widget.getByText("Prueba de controles").waitFor();
		assert.equal(await widget.getByLabel("Siguiente").isDisabled(), true);
		await widget.getByLabel("Pausar").click();
		await widget.getByLabel("Reanudar").waitFor();
		await page.keyboard.press("Control+Alt+k");
		await widget.getByLabel("Pausar").waitFor();
		await shot(page, "spotify");
		await widget.locator(".spotify-info").click();
		assert.equal(await widget.locator("progress").count(), 0);
		await store();
		await button("Plugins").click();
		await button("Desactivar").click();
		await widget.waitFor({ state: "detached" });
		const before = await count();
		await button("Cerrar").click();
		await page.keyboard.press("Control+Alt+k");
		assert.equal(await count(), before);
		await store();
		const upload = async (item) =>
			page.locator(".market input[type=file]").setInputFiles({
				name: "test.json",
				mimeType: "application/json",
				buffer: Buffer.from(JSON.stringify(item)),
			});
		await upload({});
		await page.locator(".market [role=alert]").waitFor();
		await upload(skill);
		await page.getByText(skill.instructions).waitFor();
		await button("Instalar").click();
		await button("Desactivar").click();
		await upload({ ...skill, version: "1.1.0" });
		await button("Actualizar").click();
		await button("Activar").click();
		await button("Desinstalar").click();
		await page.locator(".market .settings-empty").waitFor();
		assert.deepEqual(errors, []);
		await page.close();
	}
	for (const provider of ["claude-code", "codex", "opencode", "terminal"]) {
		const { page, errors } = await open(980, 680, {
			still: true,
			codex: true,
			additionalProviders: [
				{ key: "opencode", label: "OpenCode", ready: true },
				{ key: "terminal", label: "Terminal", ready: true },
			],
			prefs: {
				provider,
				starter: "Seguí las reglas del proyecto.",
				inputLimit: "4000",
			},
		});
		await page.locator(".composer textarea").waitFor();
		await page.evaluate(
			([k, item]) => {
				localStorage.setItem(
					k,
					JSON.stringify([
						{
							id: item.id,
							version: item.version,
							enabled: true,
							grant: "agent.readonly",
							file: item,
						},
						{ id: "covalos.debug", version: "1.0.0", enabled: false },
					]),
				);
			},
			[key, skill],
		);
		await page.reload();
		const box = page.getByLabel("Tarea para Luma");
		await box.fill(
			`Seguí las reglas del proyecto.\n\n/${skill.id} Revisá este error.`,
		);
		await box.press("Enter");
		await page.waitForFunction(() => !!window.qa.sent);
		const task = await page.evaluate(() => window.qa.sent);
		assert.equal(task.provider, provider);
		assert.equal(task.edits, false);
		assert.equal(task.guide.inputLimit, 4000);
		assert.deepEqual(task.guide.skills, []);
		assert.deepEqual(task.guide.manual, {
			id: skill.id,
			instructions: skill.instructions,
		});
		assert.ok(!task.prompt.includes(skill.instructions));
		await page.reload();
		await box.fill(`No apliques /${skill.id}. Explicá el error.`);
		await box.press("Enter");
		await page.waitForFunction(() => !!window.qa.sent);
		const other = await page.evaluate(() => window.qa.sent);
		assert.equal(other.guide.manual, undefined);
		assert.deepEqual(other.guide.skills, []);
		assert.deepEqual(errors, []);
		await page.close();
	}
}
