// Real build with a simulated Tauri boundary. Never starts a provider or the native window.
import assert from "node:assert/strict";

export async function assistUI({ open, emit, shot, fits }) {
	const send = async (page, text) => {
		const draft = page.getByLabel("Tarea para Luma");
		await draft.fill(text);
		const before = await page.evaluate(
			() => window.qa.calls.filter(([n]) => n === "turn_start").length,
		);
		await draft.press("Enter");
		await page.waitForFunction(
			(n) =>
				window.qa.calls.filter(([name]) => name === "turn_start").length > n,
			before,
		);
		return page.evaluate(() => window.qa.sent);
	};
	const enter = async (page) => {
		await page
			.locator(".task")
			.filter({ hasText: "Corregir el total" })
			.first()
			.click();
		await page.locator(".messages .asked").first().waitFor();
	};
	{
		const { page, errors } = await open(1280, 760, {
			still: true,
			prefs: {
				starter: "Leé las normas del proyecto.",
				inputLimit: "8000",
				turnMinutes: "5",
			},
		});
		await enter(page);
		const box = page.getByLabel("Tarea para Luma");
		await box.fill("Otra cosa: cambiá el color del botón.");
		const split = page.locator('[data-kind="split"] button');
		await split.waitFor();
		assert.equal(await split.getAttribute("aria-pressed"), "true");
		assert.equal(await page.locator('[data-kind="lean"]').count(), 0);
		await split.click();
		assert.equal(await split.getAttribute("aria-pressed"), "false");
		await page.locator('[data-kind="lean"]').waitFor();
		await split.click();
		await page.waitForFunction(() =>
			document.querySelector(".model-button").textContent.includes("Haiku"),
		);
		assert.equal(await page.locator(".gauge-button").innerText(), "");
		await fits(page, "fresh task");
		await shot(page, "new-task");
		const task = await send(page, "Otra cosa: cambiá el color del botón.");
		assert.equal(task.thread, null);
		assert.equal(task.fork, null);
		assert.equal(task.compact, false);
		assert.equal(task.model, "haiku");
		assert.equal(task.effort, "low");
		assert.ok(
			task.prompt.startsWith("Leé las normas del proyecto.\n\nOtra cosa:"),
		);
		assert.deepEqual(task.guide, {
			profile: "balanced",
			skills: ["verify"],
			map: true,
			facts: [],
			inputLimit: 8000,
			turnMinutes: 5,
		});
		assert.deepEqual(errors, []);
		await page.close();
	}
	{
		const { page, errors } = await open(700, 540, {
			still: true,
			codex: true,
			prefs: { profile: "save", provider: "codex", budget: "3" },
		});
		await page
			.locator(".task")
			.filter({ hasText: "Agregar prueba para descuentos" })
			.first()
			.click();
		await page.locator(".messages .asked").first().waitFor();
		await emit(page, {
			thread: "t2",
			type: "message",
			message: {
				seq: 750,
				role: "usage",
				path: null,
				body: "410000\n40\n\n\n\n39000\n4000\n327000\n0",
			},
		});
		await page.locator('[data-kind="lean"]').waitFor();
		await page.locator(".gauge-button").click();
		await page.getByText("Contexto estimado").waitFor();
		await page.getByText("Entrada desde caché").waitFor();
		await page.keyboard.press("Escape");
		await fits(page, "estimated context");
		await shot(page, "codex-context");
		const task = await send(page, "Corregí el error que quedó");
		assert.equal(task.provider, "codex");
		assert.equal(task.budget, null);
		assert.equal(task.compact, true);
		assert.equal(task.thread, "t2");
		assert.deepEqual(task.guide.skills, ["handoff", "debug", "test", "verify"]);
		assert.deepEqual(errors, []);
		await page.close();
	}
	for (const verify of ["off", "full"]) {
		const { page, errors } = await open(1280, 760, {
			still: true,
			prefs: { verifyProjects: { w1: verify } },
		});
		await enter(page);
		await page.evaluate(() => {
			window.qa.fastTests = true;
		});
		await emit(page, {
			type: "status",
			thread: "t1",
			status: "done",
			edited: ["src/refund.ts"],
		});
		await page
			.getByRole("button", { name: /1 archivo editado.*problema/ })
			.waitFor();
		const ids = await page.evaluate(() =>
			window.qa.calls.filter(([n]) => n === "check_run").map(([, a]) => a.id),
		);
		assert.deepEqual(ids, verify === "full" ? ["types:", "tests:"] : []);
		if (verify === "full") {
			await shot(page, "verified");
			const task = await send(page, "Solucioná lo pendiente");
			assert.ok(task.guide.facts.some((line) => line.includes("TS2322")));
			assert.ok(task.guide.facts.every((line) => !line.includes("sin usar")));
			assert.equal(task.effort, "high");
			await emit(page, { type: "status", thread: "t1", status: "done" });
			const follow = await send(page, "No cambies nada, revisá cómo está");
			assert.equal(follow.edits, false);
			assert.deepEqual(follow.guide.facts, []);
		} else {
			await emit(page, { type: "files", paths: ["src/refund.ts"] });
			await page
				.getByText(/Los archivos cambiaron/)
				.first()
				.waitFor();
			const follow = await send(page, "Revisá otra vez");
			assert.deepEqual(follow.guide.facts, []);
		}
		assert.deepEqual(errors, []);
		await page.close();
	}
	{
		const { page, errors } = await open(1280, 760, {
			still: true,
			prefs: { verifyProjects: { w1: "full" } },
		});
		await enter(page);
		await page.evaluate(() => {
			window.qa.holdTypes = true;
			window.qa.fastTests = true;
		});
		await emit(page, {
			type: "status",
			thread: "t1",
			status: "done",
			edited: ["src/refund.ts"],
		});
		await page.waitForFunction(() => !!window.qa.releaseTypes);
		await emit(page, { type: "files", paths: ["src/refund.ts"] });
		await page
			.getByText(/Los archivos cambiaron/)
			.first()
			.waitFor();
		await page.evaluate(() => window.qa.releaseTypes());
		await page.waitForTimeout(150);
		assert.deepEqual(
			await page.evaluate(() =>
				window.qa.calls.filter(([n]) => n === "check_run").map(([, a]) => a.id),
			),
			["types:"],
		);
		assert.deepEqual(errors, []);
		await page.close();
	}
	for (const provider of ["opencode", "terminal"]) {
		const { page, errors } = await open(980, 680, {
			still: true,
			additionalProviders: [{ key: provider, label: provider, ready: true }],
			prefs: { provider, textHints: true, budget: "1", inputLimit: "4000" },
		});
		await page.locator(".composer textarea").waitFor();
		const task = await send(page, "Explicá el error del carrito");
		assert.equal(task.provider, provider);
		assert.deepEqual(
			[task.edits, task.model, task.effort, task.budget],
			[false, null, null, null],
		);
		assert.deepEqual(task.guide, {
			profile: "balanced",
			skills: ["debug"],
			map: true,
			facts: [],
			inputLimit: 4000,
			turnMinutes: 0,
		});
		assert.deepEqual(errors, []);
		await page.close();
	}
}
