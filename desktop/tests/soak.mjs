// Opt in with node tests/ui.mjs soak. Drive an isolated built bundle for an
// hour; all native calls are local doubles, no conversation or provider is used.
import assert from "node:assert/strict";
import { writeFile } from "node:fs/promises";
import { setTimeout as pause } from "node:timers/promises";
export async function editorSession({ open, shot, fits }) {
	const seconds = Math.max(5, Number(process.env.COVALOS_SOAK_SECONDS) || 3600);
	const { page, errors } = await open(1360, 768, { still: true, ready: false });
	const begin = Date.now(),
		deadline = begin + seconds * 1000;
	const report = {
		seconds,
		cycles: 0,
		saves: 0,
		checks: 0,
		completed: false,
		elapsed: 0,
	};
	const record = async () => {
		report.elapsed = Math.round((Date.now() - begin) / 1000);
		await writeFile(
			`.qa/editor-${seconds}s.json`,
			JSON.stringify(report, null, 2),
		);
	};
	const cm = page.locator(".cm-content");
	const key = (k) => page.keyboard.press(k);
	const selectFile = async (name) => {
		await page
			.locator(".tree button")
			.filter({ hasText: name })
			.first()
			.click();
		await page.getByRole("tab", { selected: true, name }).waitFor();
	};
	try {
		await page.getByRole("button", { name: /· IDE$/ }).click();
		await page.locator(".tree .entry").first().click();
		await selectFile("order.ts");
		await selectFile("refund.ts");
		await page.getByRole("button", { name: "Terminal", exact: true }).click();
		await page.locator(".xterm").waitFor();
		await page.waitForFunction(() => !!window.qa.output);
		const original = await page.evaluate(
			() => window.qa.files["src/refund.ts"],
		);
		let expected = original;
		do {
			const n = ++report.cycles;
			await page.getByRole("tab", { name: "refund.ts" }).click();
			await cm.click();
			await key("Control+End");
			await page.keyboard.insertText(`// comprobación ${n}`);
			await key("Control+z");
			await page.waitForFunction(
				() => !document.querySelector(".tab[data-active=true] .dot"),
			);
			await key("Control+End");
			await page.keyboard.insertText(`// ciclo ${n}\n`);
			expected += `// ciclo ${n}\n`;
			await key("Control+s");
			await page.waitForFunction(
				(text) => window.qa.files["src/refund.ts"] === text,
				expected,
			);
			report.saves++;
			await key("Control+g");
			const line = page.getByRole("textbox", { name: "Ir a la línea" });
			await line.fill("5:3");
			await line.press("Enter");
			await page.getByText("Lín. 5, col. 3").waitFor();
			await page.getByRole("tab", { name: "order.ts" }).click();
			await page
				.getByRole("tab", { name: "order.ts", selected: true })
				.waitFor();
			await key("Control+Shift+f");
			await page
				.getByLabel("Buscar en archivos", { exact: true })
				.fill("refund(order");
			await page.locator(".search-results button").first().click();
			await page
				.getByRole("tab", { name: "refund.ts", selected: true })
				.waitFor();
			await page.getByRole("tab", { name: "Archivos", exact: true }).click();
			await page.evaluate(
				(count) => window.qa.output(`\r\nVerificación ${count} completada\r\n`),
				n,
			);
			if (n % 3 === 1) {
				await page.getByRole("button", { name: "Ocultar terminal" }).click();
				await page
					.getByRole("button", { name: "Terminal", exact: true })
					.click();
				await page.setViewportSize({
					width: n % 2 === 1 ? 1280 : 1360,
					height: 760,
				});
			}
			await fits(page, "editor sin asistente");
			assert.deepEqual(errors, []);
			assert.equal(
				await page.evaluate(() =>
					window.qa.calls.some(([k]) =>
						["turn_start", "luma_completion"].includes(k),
					),
				),
				false,
			);
			assert.equal(
				await page.evaluate(
					() => window.qa.calls.filter(([k]) => k === "terminal_open").length,
				),
				1,
			);
			report.checks++;
			if (n === 1 || n % 20 === 0) await shot(page, "soak-current");
			await record();
			if (Date.now() >= deadline) break;
			await pause(Math.min(seconds < 60 ? 1000 : 30000, deadline - Date.now()));
		} while (Date.now() < deadline);
		assert.equal(
			await page.evaluate(() => window.qa.files["src/refund.ts"]),
			expected,
		);
		assert.equal(await page.locator(".cm-editor").count(), 1);
		assert.deepEqual(errors, []);
		await shot(page, `soak-${seconds}s`);
		report.completed = true;
	} finally {
		await record();
		await page.close();
	}
}
