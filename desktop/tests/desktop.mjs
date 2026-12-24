import assert from "node:assert/strict";
export function desktopChecks({ open, emit, shot, fits }) {
	const mode = (page, name) =>
		page.getByRole("button", { name: new RegExp(`(^|· )${name}$`) }).click();
	return {
		async modes() {
			const { page, errors } = await open(1280, 760);
			// State that must survive: an edited file with undo, a caret, a terminal and a draft.
			await mode(page, "IDE");
			await page.getByText("README.md", { exact: true }).click();
			const cm = page.locator(".cm-content");
			await cm.click();
			await page.keyboard.press("Control+End");
			await page.keyboard.type("nota");
			await page.keyboard.press("ArrowLeft");
			const caret = await page.locator(".status").innerText();
			await page.evaluate(() => {
				window.kept = document.querySelector(".cm-editor");
			});
			await page.keyboard.press("Control+Backquote");
			await page.waitForFunction(() => window.qa.output !== undefined);
			await shot(page, "ide");
			await page.getByRole("button", { name: /Abrir la conversación/ }).click();
			await page.getByLabel("Tarea para Luma").fill("borrador");
			await page.waitForTimeout(400);
			await fits(page, "ide panel");
			await shot(page, "ide-panel");
			// Panel and terminal controls are both reachable.
			assert.equal(
				await page.evaluate(() => {
					const r = document
						.querySelector('[aria-label="Cerrar terminal"]')
						.getBoundingClientRect();
					return !!document
						.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
						?.closest('[aria-label="Cerrar terminal"]');
				}),
				true,
			);
			await page.getByRole("button", { name: "Agrandar el panel" }).click();
			await page.waitForTimeout(400);
			await shot(page, "ide-wide");
			await page.keyboard.press("Control+e");
			await page.waitForTimeout(400);
			await shot(page, "ade-sheet");
			assert.equal(
				await page.getByLabel("Tarea para Luma").inputValue(),
				"borrador",
			);
			assert.equal(
				await page.evaluate(
					() => window.kept === document.querySelector(".cm-editor"),
				),
				true,
			);
			assert.equal(await page.locator(".status").innerText(), caret);
			await cm.click();
			// Slow typing leaves more than one step to undo.
			for (let n = 0; n < 4; n++) {
				await page.keyboard.press("Control+z");
				await page.waitForTimeout(60);
				if (!(await page.getByText("sin guardar").count())) break;
			}
			assert.equal(await page.getByText("sin guardar").count(), 0);
			assert.equal(
				await page.evaluate(
					() => window.qa.calls.filter(([n]) => n === "terminal_open").length,
				),
				1,
			);
			assert.deepEqual(errors, []);
			await page.close();
		},
		async switching() {
			const { page, errors } = await open(1280, 760);
			await page.getByLabel("Tarea para Luma").fill("Creá el módulo");
			await page.keyboard.press("Enter");
			await page.getByRole("button", { name: "Detener" }).waitFor();
			const thread = "t9";
			await emit(page, {
				type: "write",
				thread,
				path: "src/nuevo.ts",
				old: null,
			});
			await page.locator(".cm-content").waitFor();
			// The first change of a new profile makes the engine compile its shaders, which it then
			// keeps on disk. `native.mjs` checks the real window the second time it opens.
			for (let i = 0; i < 2; i++) {
				await page.locator('.modes [aria-pressed="false"]').click();
				await page.waitForTimeout(500);
			}
			// A new browser starts its GPU process during the first second. Measure after that.
			await page.evaluate(
				() =>
					new Promise((done) => {
						let last = performance.now();
						let steady = last;
						const step = (t) => {
							if (t - last > 30) steady = t;
							last = t;
							if (t - steady > 1200) done();
							else requestAnimationFrame(step);
						};
						requestAnimationFrame(step);
					}),
			);
			// The text arrives while the mode changes eight times.
			const run = await page.evaluate(async (thread) => {
				const rows = Array.from(
					{ length: 90 },
					(_, i) => `export const v${i} = ${i};\n`,
				);
				const editor = document.querySelector(".cm-editor");
				const gaps = [];
				let last = performance.now();
				let on = true;
				const watch = (t) => {
					gaps.push(t - last);
					last = t;
					if (on) requestAnimationFrame(watch);
				};
				requestAnimationFrame(watch);
				let seen = 0;
				for (const [i, text] of rows.entries()) {
					window.qa.emit({ type: "writeText", thread, text });
					if (i % 11 === 5) {
						const want = document.querySelector(
							'.modes [aria-pressed="false"]',
						);
						want.click();
						seen++;
					}
					await new Promise((done) => setTimeout(done, 25));
				}
				window.qa.emit({ type: "writeEnd", thread });
				window.qa.disk("src/nuevo.ts", rows.join(""));
				await new Promise((done) => setTimeout(done, 700));
				on = false;
				gaps.sort((a, b) => a - b);
				return {
					seen,
					same: editor === document.querySelector(".cm-editor"),
					text: rows.join(""),
					p95: gaps[Math.floor(gaps.length * 0.95)],
					worst: gaps.at(-1),
				};
			}, thread);
			assert.equal(run.seen, 8);
			assert.ok(run.same, "the editor was created again");
			await page.waitForFunction(
				() =>
					document
						.querySelector(".cm-content")
						.getAttribute("contenteditable") === "true",
			);
			await page.locator(".cm-content").click();
			await page.keyboard.press("Control+End");
			await page.keyboard.type("//");
			await page.keyboard.press("Control+s");
			await page.waitForFunction(() =>
				window.qa.files["src/nuevo.ts"].endsWith("//"),
			);
			assert.equal(
				await page.evaluate(() => window.qa.files["src/nuevo.ts"]),
				`${run.text}//`,
			);
			console.log(
				`  switching: p95 ${run.p95.toFixed(1)} ms, worst ${run.worst.toFixed(1)} ms`,
			);
			assert.ok(run.worst < 70, `a frame took ${run.worst} ms`);
			assert.deepEqual(errors, []);
			await page.close();
		},
		async chats() {
			const { page, errors } = await open(1280, 760, { still: true });
			await page.locator(".resume button").first().click();
			await page.getByLabel("Tarea para Luma").fill("uno");
			await page.getByRole("button", { name: /^Agregar prueba/ }).click();
			assert.equal(await page.getByLabel("Tarea para Luma").inputValue(), "");
			await page.keyboard.press("Control+b");
			const tabs = page.getByRole("tablist", {
				name: "Conversaciones abiertas",
			});
			assert.equal(await tabs.getByRole("tab").count(), 2);
			await fits(page, "chats");
			await shot(page, "chat-tabs");
			await tabs.getByRole("tab", { name: /Corregir/ }).click();
			assert.equal(
				await page.getByLabel("Tarea para Luma").inputValue(),
				"uno",
			);
			await page
				.getByRole("button", { name: /Cerrar pestaña Corregir/ })
				.click();
			await tabs
				.getByRole("tab", { name: /Agregar/, selected: true })
				.waitFor();
			await page.getByRole("button", { name: "Nueva tarea" }).click();
			await tabs
				.getByRole("tab", { name: "Nueva tarea", selected: true })
				.waitFor();
			await page.keyboard.press("Control+b");
			// Closing the tab kept the task.
			await page
				.getByRole("button", { name: /^Corregir el total/ })
				.first()
				.waitFor();
			assert.deepEqual(errors, []);
			await page.close();
		},
		async bridges() {
			const { page, errors } = await open(1280, 760, { completed: true });
			await page.evaluate(() => {
				window.qa.emit({ epoch: 1, type: "files", paths: [] });
			});
			await page.locator(".resume button").first().click();
			await emit(page, {
				type: "message",
				thread: "t1",
				message: {
					seq: 40,
					role: "tool",
					body: "Edit\nsrc/refund.ts:6",
					path: "src/refund.ts",
				},
			});
			await page.locator(".tool .path", { hasText: ":6" }).click();
			await page.getByText("Lín. 6, col. 1").waitFor();
			await mode(page, "IDE");
			await page.locator(".cm-line").nth(4).click({ clickCount: 3 });
			await page.locator(".ask-luma").waitFor();
			await page.waitForTimeout(400);
			await shot(page, "ask-selection");
			await page.getByRole("button", { name: /Pedir a Luma/ }).click();
			await page.locator(".quote:not([data-kind])").waitFor();
			await page.keyboard.type("Explicame esto");
			await page.waitForTimeout(400);
			await shot(page, "quote");
			await page.keyboard.press("Enter");
			await page.waitForFunction(() =>
				window.qa.calls.some(([n]) => n === "turn_start"),
			);
			const prompt = await page.evaluate(
				() => window.qa.calls.find(([n]) => n === "turn_start")[1].task.prompt,
			);
			assert.match(
				prompt,
				/^Explicame esto\n\nsrc\/refund\.ts, línea 5:\n```typescript\n\tconst lines = [^\n]+\n```$/,
			);
			await page
				.locator(".quote:not([data-kind])")
				.waitFor({ state: "detached" });
			await page.keyboard.press("Control+Backquote");
			await page.waitForFunction(() => window.qa.output !== undefined);
			await page.evaluate(() =>
				window.qa.output("npm test\r\nError: total es NaN\r\n"),
			);
			await page.waitForTimeout(150);
			await page
				.getByRole("button", { name: "Llevar la salida a Luma" })
				.click();
			await page
				.locator(".quote", { hasText: "Salida de la terminal" })
				.waitFor();
			assert.match(
				await page.locator(".quote .clip").getAttribute("title"),
				/Error: total es NaN$/,
			);
			assert.deepEqual(errors, []);
			await page.close();
		},
		async navigate() {
			const { page, errors } = await open(1360, 768, {
				still: true,
				completed: true,
			});
			await page.locator(".resume button").first().click();
			await page.locator(".tool .path").last().click();
			const cm = page.locator(".cm-content");
			await cm.click();
			await page.keyboard.press("Control+g");
			const line = page.getByRole("textbox", { name: "Ir a la línea" });
			await line.fill("5:3");
			await line.press("Enter");
			await page.getByText("Lín. 5, col. 3").waitFor();
			await page
				.locator(".crumb strong")
				.filter({ hasText: "refund" })
				.waitFor();
			await page.keyboard.press("Control+Shift+o");
			const symbol = page
				.locator(".symbol-list button")
				.filter({ hasText: "refund" });
			await symbol.waitFor();
			assert.equal(
				await page.evaluate(() => document.activeElement?.tagName),
				"INPUT",
			);
			await shot(page, "outline");
			await symbol.click();
			await page.keyboard.press("Control+g");
			await line.fill("1:17");
			await line.press("Enter");
			await page.keyboard.press("Control+f");
			await page.locator(".cm-search").waitFor();
			await page.keyboard.type("order");
			await shot(page, "find-in-file");
			await page.keyboard.press("Escape");
			await cm.click();
			// The shortcut of the project must win over the search of the open file.
			await page.keyboard.press("Control+Shift+f");
			await page.getByLabel("Buscar en archivos", { exact: true }).waitFor();
			await cm.click();
			await page.keyboard.press("Control+g");
			await line.fill("1:17");
			await line.press("Enter");
			await page.keyboard.press("F12");
			await page
				.getByRole("tab", { name: "order.ts", selected: true })
				.waitFor();
			await page.getByText(/Lín. 2, col./).waitFor();
			await shot(page, "definition");
			await fits(page, "definitions");
			assert.deepEqual(errors, []);
			await page.close();
		},
		async completion() {
			const { page, errors } = await open(1280, 760, {
				still: true,
				completed: true,
			});
			await page.locator(".resume button").first().click();
			await page.locator(".tool .path").last().click();
			const cm = page.locator(".cm-content");
			await cm.click();
			await page.keyboard.press("Control+End");
			await page.keyboard.type("export fun");
			const hint = page.locator(".cm-inline-hint");
			await hint.waitFor();
			assert.match(await hint.textContent(), /^ction refund/);
			await shot(page, "completion");
			await page.keyboard.press("Control+ArrowRight");
			assert.match(await hint.textContent(), /^ refund/);
			await page.keyboard.press("Escape");
			await hint.waitFor({ state: "detached" });
			await page.keyboard.type(" re");
			await hint.waitFor();
			await page.keyboard.press("Tab");
			await hint.waitFor({ state: "detached" });
			assert.equal(
				await page.evaluate(() =>
					window.qa.calls.some(([n]) => n === "luma_completion"),
				),
				false,
			);
			await page.keyboard.press("Alt+Backslash");
			await page.getByText("Cancelar", { exact: true }).click();
			assert.equal(
				await page.evaluate(() =>
					window.qa.calls.some(([n]) => n === "luma_completion"),
				),
				false,
			);
			await page.keyboard.press("Alt+Backslash");
			await page.getByText("Pedir sugerencia", { exact: true }).click();
			await hint.waitFor();
			assert.equal(
				await page.evaluate(
					() => window.qa.calls.filter(([n]) => n === "luma_completion").length,
				),
				1,
			);
			assert.deepEqual(errors, []);
			await page.close();
		},
		async diagnostics() {
			const { page, errors } = await open(1280, 760, {
				still: true,
				completed: true,
			});
			await page.getByRole("button", { name: /· IDE$/ }).click();
			await page.getByText("package.json", { exact: true }).click();
			const cm = page.locator(".cm-content");
			await cm.click();
			await page.keyboard.press("Control+Home");
			await page.keyboard.type("!");
			await page.locator(".cm-diagnostic-error").first().waitFor();
			await page.locator(".tab .issue-count").waitFor();
			await page.keyboard.press("Control+z");
			await page.locator(".cm-diagnostic-error").waitFor({ state: "detached" });
			await page.locator(".tree .entry").first().click();
			await page
				.locator(".tree button")
				.filter({ hasText: "refund.ts" })
				.click();
			await page
				.getByRole("tab", { name: "refund.ts", selected: true })
				.waitFor();
			await cm.click();
			await page.keyboard.press("Control+End");
			await page.keyboard.type("const x = ;");
			await page.locator(".cm-diagnostic-error").first().waitFor();
			await shot(page, "diagnostics");
			await page.keyboard.press("Control+z");
			await page.locator(".cm-diagnostic-error").waitFor({ state: "detached" });
			assert.deepEqual(errors, []);
			await page.close();
		},
		async project() {
			const { page, errors } = await open(1280, 760, {
				still: true,
				completed: true,
			});
			await page.locator(".composer").waitFor();
			await page.keyboard.press("Control+Shift+f");
			const q = page.getByLabel("Buscar en archivos", { exact: true });
			await page.evaluate(() => {
				window.qa.searchDelay = 1500;
			});
			await q.fill("quantity");
			await page.getByRole("button", { name: "Cancelar búsqueda" }).click();
			await page.getByText("Cancelada · Enter para repetir").waitFor();
			await page.evaluate(() => {
				window.qa.searchDelay = 0;
			});
			await q.press("Enter");
			await page.getByText("2 en 2 archivos").waitFor();
			await page.locator(".search-results button").first().click();
			await page.getByText(/Lín. 6, col./).waitFor();
			assert.equal(
				await page.evaluate(() => window.getSelection()?.toString()),
				"quantity",
			);
			await shot(page, "project-search");
			await fits(page, "project-search");
			assert.deepEqual(errors, []);
			await page.close();
		},
		async terminal() {
			const { page, errors } = await open(1280, 760, {
				still: true,
				completed: true,
			});
			await page.locator(".resume button").first().click();
			await page.locator(".tool .path").last().click();
			await page.locator(".cm-content").waitFor();
			await page.getByRole("button", { name: "Terminal", exact: true }).click();
			await page.locator(".xterm").waitFor();
			await page.waitForFunction(() => window.qa.output !== undefined);
			await page.keyboard.type("npm test");
			await page.waitForFunction(() =>
				window.qa.calls
					.filter(([k]) => k === "terminal_write")
					.map(([, a]) => a.data)
					.join("")
					.includes("npm test"),
			);
			await page.evaluate(() =>
				window.qa.output(
					"\r\n\x1b[32m✓\x1b[0m  refund.test.ts  3 pruebas aprobadas\r\nPS C:\\proyectos\\tienda> ",
				),
			);
			await page.waitForTimeout(150);
			await shot(page, "terminal");
			await page.getByRole("button", { name: "Ocultar terminal" }).click();
			await page.keyboard.press("Control+Backquote");
			await page.locator(".xterm").waitFor();
			assert.equal(
				await page.evaluate(
					() => window.qa.calls.filter(([n]) => n === "terminal_open").length,
				),
				1,
			);
			await page
				.getByRole("button", { name: "Altura de terminal" })
				.press("ArrowUp");
			await page.waitForFunction(() =>
				window.qa.calls.some(([n]) => n === "terminal_resize"),
			);
			await page.getByRole("button", { name: "Cerrar terminal" }).click();
			await page.waitForFunction(() =>
				window.qa.calls.some(([n]) => n === "terminal_close"),
			);
			await fits(page, "after terminal");
			assert.deepEqual(errors, []);
			await page.close();
		},
		async review() {
			const { page, errors } = await open(1280, 760, { still: true });
			await page.evaluate(() => {
				window.qa.history = [
					{
						id: "first",
						at: Date.now(),
						incomplete: false,
						files: [
							{ path: "src/precios.ts", kind: "created", status: "ready" },
							{ path: "src/order.ts", kind: "modified", status: "conflict" },
						],
					},
				];
				window.qa.files["src/precios.ts"] = "const a=1;";
			});
			await page.locator(".resume button").first().click();
			await page
				.getByRole("button", { name: "Deshacer lo que hizo Luma" })
				.click();
			const box = page.getByRole("dialog", { name: "Revisar turno" });
			await box.getByText("Modificado · Cambio posterior").waitFor();
			assert.equal(
				await box.getByRole("checkbox", { disabled: true }).count(),
				1,
			);
			await shot(page, "review");
			await box.getByRole("button", { name: /Deshacer cambios/ }).click();
			await box.getByText("Creado · Restaurado").waitFor();
			assert.equal(
				await page.evaluate(() =>
					Object.hasOwn(window.qa.files, "src/precios.ts"),
				),
				false,
			);
			await box.getByRole("button", { name: "Cerrar", exact: true }).click();
			await emit(page, {
				type: "permission",
				thread: "t1",
				request: { id: "ask", tool: "Bash", detail: "npm run test -- refund" },
			});
			await page.locator(".permission").waitFor();
			await shot(page, "permission");
			await page.getByRole("button", { name: "Rechazar" }).click();
			await page.locator(".permission").waitFor({ state: "detached" });
			assert.deepEqual(
				await page.evaluate(
					() => window.qa.calls.find(([n]) => n === "permission_answer")[1],
				),
				{ epoch: 1, thread: "t1", id: "ask", allow: false },
			);
			// A path that leaves the project is never shortened.
			const outside = "C:\\proyectos\\tienda\\..\\otro\\x.ts";
			await emit(page, {
				type: "permission",
				thread: "t1",
				request: {
					id: "far",
					tool: "Write",
					detail: JSON.stringify({ file_path: outside, content: "" }),
				},
			});
			await page
				.locator(".permission bdi")
				.getByText(outside, { exact: true })
				.waitFor();
			await page.getByRole("button", { name: "Rechazar" }).click();
			await page.locator(".permission").waitFor({ state: "detached" });
			await emit(page, {
				type: "permission",
				thread: "t1",
				request: {
					id: "ask2",
					tool: "Write",
					detail: JSON.stringify({
						file_path: "C:\\Proyectos\\tienda\\src\\total.ts",
						content: "const valor = 20;\n",
					}),
				},
			});
			await page
				.locator(".permission bdi")
				.getByText("src/total.ts", { exact: true })
				.waitFor();
			assert.equal(
				await page.locator(".permission > pre").textContent(),
				"const valor = 20;\n",
			);
			assert.equal(await page.locator(".perch").isVisible(), false);
			await page.locator(".permission summary").click();
			assert.match(
				await page.locator(".permission details pre").innerText(),
				/file_path/,
			);
			await page.getByRole("button", { name: "Permitir una vez" }).click();
			assert.equal(
				await page.evaluate(
					() =>
						window.qa.calls.filter(
							([n, a]) => n === "permission_answer" && a.allow,
						).length,
				),
				1,
			);
			assert.deepEqual(errors, []);
			await page.close();
		},
		async settings() {
			const { page, errors } = await open(1280, 800, { still: true });
			const saved = () =>
				page.evaluate(() => JSON.parse(localStorage["covalos.ui.1"] ?? "{}"));
			const root = (name) =>
				page.evaluate((n) => document.documentElement.dataset[n], name);
			const go = (name) =>
				page
					.locator(".settings-nav")
					.getByRole("button", { name, exact: true })
					.click();
			const row = (title) =>
				page.locator(".setting").filter({
					has: page.locator(".setting-text > span", {
						hasText: new RegExp(`^${title}$`),
					}),
				});
			await page.locator(".composer").waitFor();
			await page.keyboard.press("Control+,");
			await page.getByRole("heading", { name: "Ajustes" }).waitFor();

			// Every control on every page changes its value, saves it, and can go back.
			const before = await saved();
			let touched = 0;
			for (const name of [
				"General",
				"Apariencia",
				"Avisos",
				"Editor",
				"Terminal",
				"Luma",
				"Conversación",
			]) {
				await go(name);
				await fits(page, `settings ${name}`);
				await shot(page, `settings-${name.toLowerCase()}`);
				const rows = page.locator(".setting");
				for (let i = 0; i < (await rows.count()); i++) {
					const at = rows.nth(i);
					const title = await at
						.locator(".setting-text > span")
						.first()
						.innerText();
					const was = JSON.stringify(await saved());
					if (await at.getByRole("switch").count())
						await at.getByRole("switch").click();
					else if (await at.locator(".stepper").count())
						await at.getByRole("button", { name: /^Subir/ }).click();
					else if (await at.locator(".segmented").count())
						await at
							.locator('.segmented [aria-pressed="false"]')
							.first()
							.click();
					else continue;
					touched++;
					assert.notEqual(JSON.stringify(await saved()), was, `saves ${title}`);
					await at.getByRole("button", { name: /^Restaurar/ }).click();
					assert.equal(
						await at.getByRole("button", { name: /^Restaurar/ }).count(),
						0,
						`restores ${title}`,
					);
				}
			}
			assert.ok(touched > 35, `only ${touched} settings`);
			const after = await saved();
			for (const [key, value] of Object.entries(before))
				assert.deepEqual(after[key], value, key);

			// Search ignores accents and names the page each result comes from.
			await page.keyboard.press("/");
			await page.keyboard.type("tipografia");
			await row("Tipografía").waitFor();
			await shot(page, "settings-search");
			await page.keyboard.press("Escape");
			assert.equal(await page.locator("dialog[open]").count(), 1);

			// The look changes the window at once.
			await go("Apariencia");
			await row("Esquinas").getByRole("button", { name: "Suaves" }).click();
			assert.equal(await root("round"), "more");
			await row("Tema").getByRole("button", { name: "Claro" }).click();
			assert.equal(await root("theme"), "light");
			await page.getByRole("button", { name: "Restaurar esta página" }).click();
			assert.equal(await root("theme"), "dark");
			await go("Editor");
			await row("Tamaño")
				.getByRole("button", { name: /^Subir/ })
				.click();
			assert.equal(
				await page
					.locator(".settings-sample")
					.evaluate((e) => getComputedStyle(e).fontSize),
				"14px",
			);

			// A shortcut can move, cannot collide, and the old one stops working.
			await go("Atajos de teclado");
			await shot(page, "settings-atajos");
			const luma = page.getByRole("button", { name: /^Cambiar el atajo de/ });
			await luma.nth(0).click();
			await page.keyboard.press("Control+p");
			await page.locator(".combo.recording").waitFor();
			await shot(page, "settings-atajos-clash");
			await page.keyboard.press("Control+Alt+m");
			await page.locator(".combo.recording").waitFor({ state: "detached" });
			for (const name of [
				"Modelos y permisos",
				"Datos y privacidad",
				"Acerca de",
			]) {
				await go(name);
				await fits(page, `settings ${name}`);
				await shot(page, `settings-${name.toLowerCase().replaceAll(" ", "-")}`);
			}
			await go("General");
			await page.getByRole("button", { name: "Donde quedé" }).click();
			await page.keyboard.press("Escape");
			await page.locator("dialog[open]").waitFor({ state: "detached" });
			const mode = () => page.locator(".main").getAttribute("data-mode");
			assert.equal(await mode(), "ade");
			await page.keyboard.press("Control+e");
			assert.equal(await mode(), "ade");
			await page.keyboard.press("Control+Alt+m");
			assert.equal(await mode(), "ide");

			await page.reload();
			await page.locator('.main[data-mode="ide"]').waitFor();
			assert.equal((await saved()).codeSize, 14);
			assert.deepEqual(errors, []);
			await page.close();

			const small = await open(700, 460, { still: true });
			await small.page.locator(".composer").waitFor();
			await small.page.keyboard.press("Control+,");
			await small.page.locator(".settings").waitFor();
			await fits(small.page, "small settings");
			await shot(small.page, "settings-700");
			await small.page.close();
		},
		/** What each option of the editor and the conversation really does. */
		async tastes() {
			const enter = async (prefs) => {
				const it = await open(1280, 760, { still: true, prefs });
				await it.page
					.getByRole("button", { name: /Corregir el total/ })
					.first()
					.click();
				await it.page.locator(".tool .path").last().click();
				await it.page.locator(".cm-content").waitFor();
				return it;
			};
			const counts = (page) =>
				page.evaluate(() =>
					Object.fromEntries(
						[
							".cm-lineNumbers",
							".cm-activeLine",
							".cm-lineWrapping",
							".crumb",
							".rail",
							".usage.meta",
						].map((q) => [q, document.querySelectorAll(q).length > 0]),
					),
				);
			const file = (page) =>
				page.evaluate(() => window.qa.files["src/refund.ts"]);

			const on = await enter({});
			await on.page.locator(".cm-content").click();
			const shown = await counts(on.page);
			await on.page.keyboard.press("Control+End");
			await on.page.keyboard.press("Enter");
			await on.page.keyboard.type("f(");
			assert.match(
				await on.page.locator(".cm-content").innerText(),
				/f\(\)\s*$/,
			);
			assert.deepEqual(on.errors, []);
			await on.page.close();

			const off = await enter({
				lineNumbers: false,
				activeLine: false,
				wrap: false,
				crumbs: false,
				rail: false,
				usage: false,
				brackets: false,
				indent: "2",
				trim: true,
				finalLine: true,
				codeSize: 18,
				round: "less",
				chatWidth: "wide",
				enter: "ctrl",
			});
			const { page } = off;
			await page.locator(".cm-content").click();
			const hidden = await counts(page);
			for (const [q, there] of Object.entries(shown)) {
				if (q !== ".usage.meta") assert.ok(there, `${q} by default`);
				assert.equal(hidden[q], false, `${q} when it is off`);
			}
			assert.equal(
				await page
					.locator(".cm-editor")
					.evaluate((e) => getComputedStyle(e).fontSize),
				"18px",
			);
			await page.keyboard.press("Control+Home");
			await page.keyboard.type("f(   ");
			await page.keyboard.press("Enter");
			await page.keyboard.press("Control+End");
			await page.keyboard.type("// fin");
			await page.keyboard.press("Control+s");
			await page.waitForFunction(() =>
				window.qa.files["src/refund.ts"].endsWith("// fin\n"),
			);
			assert.match(await file(page), /^f\(\n {2}\S/);
			// With Ctrl+Enter chosen, Enter only adds a line.
			const draft = page.locator(".composer textarea");
			await draft.fill("uno");
			await draft.press("Enter");
			assert.equal(await draft.inputValue(), "uno\n");
			await draft.press("Control+Enter");
			await page.waitForFunction(() =>
				window.qa.calls.some(([n]) => n === "turn_start"),
			);
			assert.deepEqual(off.errors, []);
			await page.close();

			for (const autosave of ["delay", "blur"]) {
				const it = await enter({ autosave });
				await it.page.locator(".cm-content").click();
				await it.page.keyboard.press("Control+Home");
				await it.page.keyboard.type("// solo ");
				if (autosave === "blur") {
					await it.page.waitForTimeout(1500);
					assert.doesNotMatch(await file(it.page), /solo/);
					await it.page.locator(".composer textarea").click();
				}
				await it.page.waitForFunction(() =>
					window.qa.files["src/refund.ts"].startsWith("// solo "),
				);
				assert.deepEqual(it.errors, []);
				await it.page.close();
			}
		},
		async replay() {
			const { page, errors } = await open(1280, 760, {
				still: false,
				completed: true,
			});
			await page.evaluate(() => {
				window.qa.history = [
					{
						id: "turno",
						at: Date.now(),
						incomplete: false,
						steps: 1,
						files: [
							{ path: "src/refund.ts", kind: "modified", status: "ready" },
						],
					},
				];
			});
			await page.locator(".resume button").first().click();
			await page.getByRole("button", { name: "Repetir el turno" }).click();
			const box = page.getByRole("dialog", { name: "Repetir el turno" });
			// The steps are the messages of the turn, without its usage.
			await box.getByText("Paso 1 de 7").waitFor();
			assert.equal(await box.locator("li").count(), 7);
			// The command shows what was run. Its output was never recorded.
			await box.getByRole("button", { name: /Ejecutó/ }).click();
			await box.getByText("npm test -- refund").last().waitFor();
			await box.getByRole("button", { name: /Editó/ }).click();
			await box.locator(".cm-insertedLine, .cm-changedLine").first().waitFor();
			assert.match(
				await box.locator(".cm-content").innerText(),
				/l\.price \* l\.quantity/,
			);
			await page.waitForTimeout(350);
			await shot(page, "replay");
			await fits(page, "replay");
			// Playing from before the edit types it, and pausing holds it there.
			await box.getByRole("button", { name: "Paso anterior" }).click();
			await box.getByRole("button", { name: "4×" }).click();
			await box.getByRole("button", { name: "Reproducir" }).click();
			await box.getByText("Paso 5 de 7").waitFor();
			await box.getByText("Paso 7 de 7").waitFor();
			await box.getByRole("button", { name: "Reproducir" }).waitFor();
			// Going back to the start puts the files as they were, and forward again.
			await box.getByLabel("Momento del turno").fill("0");
			await box.getByRole("button", { name: "Volver al inicio" }).click();
			await box.getByText(/Listo: refund.ts/).waitFor();
			const file = () => page.evaluate(() => window.qa.files["src/refund.ts"]);
			assert.doesNotMatch(await file(), /quantity, 0/);
			await box.getByRole("button", { name: /Editó/ }).click();
			await box.getByRole("button", { name: "Volver a este paso" }).click();
			await box.getByText(/Listo: refund.ts/).waitFor();
			assert.match(await file(), /quantity, 0/);
			await page.keyboard.press("Escape");
			await box.waitFor({ state: "detached" });
			// The money of each project, with what a provider does not report.
			await page.getByRole("button", { name: "Uso y límites" }).click();
			const spending = page.locator(".spending");
			await spending.getByText("tienda").click();
			await spending.getByText("Agregar prueba").waitFor();
			assert.match(await spending.innerText(), /US\$ 1,24[\s\S]*Sin costo/);
			assert.equal(await spending.getByText("viejo").count(), 0);
			await spending.scrollIntoViewIfNeeded();
			await shot(page, "spending");
			await fits(page, "spending");
			assert.deepEqual(errors, []);
		},
		async web() {
			// A page of the project, served by its own server and with an error of its own.
			let color = "#333333";
			const home = "http://localhost:5173/";
			const { page, errors } = await open(1280, 760, {
				still: true,
				site: {
					[home]: () =>
						`<!doctype html><title>Tienda</title><style>body{font:16px system-ui;margin:0;padding:28px;background:#fbf8f1}button{color:#fff;background:${color};border:0;border-radius:9px;padding:12px 20px}</style><h1>Tu pedido</h1><p>Dos productos listos para devolver.</p><button id="refund-total" class="primary action">Devolver total</button><script>setTimeout(()=>{throw new Error("stock no existe")},60)</script>`,
				},
			});
			await page.evaluate(() => {
				window.qa.files["src/Refund.tsx"] =
					'export function Refund() {\n\treturn (\n\t\t<button id="refund-total" className="primary action">\n\t\t\tDevolver total\n\t\t</button>\n\t);\n}\n';
			});
			await page.locator(".composer").waitFor();
			await page.keyboard.press("Control+Shift+B");
			const view = page.locator(".web");
			// Only this computer: another address does not load.
			await view.getByLabel("Dirección").fill("https://example.com");
			await page.keyboard.press("Enter");
			await view.getByRole("alert").waitFor();
			assert.equal(await view.locator("iframe").count(), 0);
			await shot(page, "web-start");
			await view.getByRole("button", { name: "localhost:5173" }).click();
			const pick = view.getByRole("button", { name: "Señalar un elemento" });
			await page.waitForFunction(
				() =>
					!document.querySelector('[aria-label="Señalar un elemento"]')
						.disabled,
			);
			await view.locator(".web-failures").getByText("1").first().waitFor();
			const site = page.frameLocator(".web iframe");
			await pick.click();
			await site.locator("#refund-total").hover();
			await shot(page, "web-pick");
			await site.locator("#refund-total").click();
			const card = view.locator(".web-card");
			await card.getByText("Posible: src/Refund.tsx:3").waitFor();
			await shot(page, "web");
			await fits(page, "web");
			// Each size keeps its real width: the page believes it is that screen.
			await view.getByRole("button", { name: "Móvil" }).click();
			assert.equal(await site.locator("html").evaluate(() => innerWidth), 390);
			await page.waitForTimeout(80);
			await shot(page, "web-phone");
			await fits(page, "web phone");
			await view.getByRole("button", { name: "Escritorio" }).click();
			await card.getByRole("button", { name: "Pedir a Luma" }).click();
			await page.locator(".quote").getByText("Devolver total").waitFor();
			await page.getByLabel("Tarea para Luma").fill("Hacelo verde");
			await page.getByRole("button", { name: "Enviar", exact: true }).click();
			const prompt = await page.evaluate(
				() => window.qa.calls.find(([n]) => n === "turn_start")[1].task.prompt,
			);
			assert.match(prompt, /src\/Refund\.tsx:3/);
			assert.match(prompt, /Selector: #refund-total/);
			// When she finishes, the page itself says what changed.
			color = "#0a7d4f";
			await view.getByRole("button", { name: "Recargar" }).click();
			const thread = await page.evaluate(
				() =>
					window.qa.calls.findLast(([n]) => n === "thread_messages")[1].thread,
			);
			await emit(page, { type: "status", thread, status: "done" });
			await card.getByText("Lo que cambió en la página").waitFor();
			assert.match(await card.innerText(), /Fondo[\s\S]*#0a7d4f/);
			await shot(page, "web-result");
			await card.getByRole("button", { name: "Cerrar el resultado" }).click();
			// Opening the code leaves the page as it was, one click away.
			await pick.click();
			await site.locator("#refund-total").click();
			await card.getByRole("button", { name: "Abrir código" }).click();
			await page.locator(".status").getByText("Lín. 3").waitFor();
			assert.equal(await view.isVisible(), false);
			await page.getByRole("button", { name: "Página del proyecto" }).click();
			assert.ok(await view.isVisible());
			assert.deepEqual(
				errors.filter((e) => !/stock no existe/.test(e)),
				[],
			);
		},
		// Luma sits at the end of the conversation: the last line must clear her in both modes.
		async follow() {
			const { page, errors } = await open(1280, 760, { still: true });
			await page
				.getByRole("button", { name: /Corregir el total/ })
				.first()
				.click();
			await page.locator(".said").last().waitFor();
			await mode(page, "IDE");
			const folded = page.locator(".dock-luma > button");
			if (await folded.count()) await folded.click();
			const gap = () =>
				page.evaluate(() => {
					const last = document.querySelector(".messages").lastElementChild;
					return (
						document.querySelector(".perch").getBoundingClientRect().top -
						last.getBoundingClientRect().bottom
					);
				});
			for (let n = 0; n < 20 && (await gap()) < 0; n++)
				await page.waitForTimeout(50);
			assert.ok((await gap()) >= 0, `${await gap()}`);
			await shot(page, "follow");
			assert.deepEqual(errors, []);
			await page.close();
		},
		async compose() {
			const { page, errors } = await open(1280, 760, { still: true });
			const box = page.getByLabel("Tarea para Luma");
			await box.click();
			await page.keyboard.type("Revisá @refu");
			const list = page.getByRole("listbox", { name: "Archivos del proyecto" });
			await list.getByRole("option").first().waitFor();
			await shot(page, "mention");
			await fits(page, "mention");
			// The Enter that beats the list waits for the right file.
			await page.keyboard.type("nd.ts");
			await page.keyboard.press("Enter");
			await list.waitFor({ state: "detached" });
			assert.equal(await box.inputValue(), "Revisá @src/refund.ts ");
			assert.equal(await list.count(), 0);
			// A large screenshot leaves small, and a text file travels whole.
			const wide = await page.evaluate(async () => {
				const canvas = new OffscreenCanvas(3000, 1500);
				const g = canvas.getContext("2d");
				g.fillStyle = "#3b6";
				g.fillRect(0, 0, 3000, 1500);
				const bytes = await (await canvas.convertToBlob()).arrayBuffer();
				return [...new Uint8Array(bytes)];
			});
			const add = (files) =>
				page.locator('.composer input[type="file"]').setInputFiles(files);
			await add([
				{
					name: "pantalla.png",
					mimeType: "image/png",
					buffer: Buffer.from(wide),
				},
				{
					name: "notas.md",
					mimeType: "",
					buffer: Buffer.from("# Notas\r\n```\nx\n```"),
				},
			]);
			await page.locator(".carried .quote").nth(1).waitFor();
			await shot(page, "attached");
			await fits(page, "attached");
			// A program is not text: it says so and nothing is added.
			await add([
				{
					name: "app.exe",
					mimeType: "",
					buffer: Buffer.from([0x4d, 0x5a, 0, 255]),
				},
			]);
			await page.getByText("No se pudo leer app.exe").waitFor();
			assert.equal(await page.locator(".carried .quote").count(), 2);
			await shot(page, "refused");
			// Sending right after adding waits for the picture.
			await add([
				{ name: "otra.png", mimeType: "image/png", buffer: Buffer.from(wide) },
			]);
			await add([{ name: "fin.md", mimeType: "", buffer: Buffer.from("fin") }]);
			await box.press("Enter");
			await page.locator(".asked").waitFor();
			const task = await page.evaluate(
				() => window.qa.calls.find(([n]) => n === "turn_start")[1].task,
			);
			assert.equal(
				task.prompt,
				"Revisá @src/refund.ts\n\nnotas.md:\n````markdown\n# Notas\n```\nx\n```\n````\n\nfin.md:\n```markdown\nfin\n```\n\nImágenes adjuntas: pantalla.png, otra.png",
			);
			assert.equal(task.images.length, 2);
			const side = await page.evaluate(async ({ media, data }) => {
				const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
				const image = await createImageBitmap(
					new Blob([bytes], { type: media }),
				);
				return image.width;
			}, task.images[0]);
			assert.equal(side, 1568);
			assert.equal(await page.locator(".carried").count(), 0);
			await shot(page, "sent");
			await page.locator(".asked .named").click();
			await page.locator(".tab", { hasText: "refund.ts" }).waitFor();
			assert.deepEqual(errors, []);
			await page.close();
		},
		async presence() {
			const { page, errors } = await open(1280, 760, {
				still: true,
				prefs: { welcome: "last" },
			});
			await page.evaluate(() => {
				window.qa.files["package.json"] = '{\n\t"name": "tienda",\n}\n';
			});
			const nudge = page.locator(".nudge");
			await page.locator(".composer").waitFor();
			await page.keyboard.press("Control+P");
			await page.keyboard.type("package.json");
			// Without waiting for the list: a quick Enter opens it all the same.
			await page.keyboard.press("Enter");
			await page.locator(".cm-diagnostic-error").first().waitFor();
			// The start says it, and beside the code Luma does.
			await page
				.locator(".resume")
				.getByText("package.json:3 tiene un error")
				.waitFor();
			await shot(page, "findings");
			await fits(page, "findings");
			await page
				.getByRole("radio", { name: "IDE" })
				.or(page.getByRole("button", { name: "IDE" }))
				.first()
				.click();
			if ((await page.locator(".dock-luma").count()) === 0)
				await page.getByRole("button", { name: "Plegar a Luma" }).click();
			await nudge.getByText("package.json:3").waitFor();
			await shot(page, "nudge");
			await fits(page, "nudge");
			await nudge.getByRole("button", { name: "Ir" }).click();
			await page.keyboard.type(" ");
			// While writing she keeps quiet, and comes back after.
			await nudge.waitFor({ state: "detached" });
			await nudge.waitFor();
			await nudge.getByRole("button", { name: "Dejarlo de lado" }).click();
			await nudge.waitFor({ state: "detached" });
			// Once solved, the same mistake is news again.
			await page.locator(".cm-content").focus();
			for (const key of ["ArrowUp", "End", "Backspace"])
				await page.keyboard.press(key);
			await page
				.locator(".cm-diagnostic-error")
				.first()
				.waitFor({ state: "detached" });
			await page.waitForTimeout(2500);
			await page.keyboard.type(",");
			await nudge.getByText("package.json:3").waitFor();
			await nudge.getByRole("button", { name: "Dejarlo de lado" }).click();
			await nudge.waitFor({ state: "detached" });
			await page.locator(".cm-content").focus();
			await page.keyboard.press("ArrowDown");
			// What repeats is offered once, saved in sight and sent with the next task.
			await page.locator(".dock-luma > button").click();
			const box = page.getByLabel("Tarea para Luma");
			const ask = async (text) => {
				await box.fill(text);
				await box.press("Enter");
				await page.locator(".asked", { hasText: text }).waitFor();
				await emit(page, { type: "status", thread: "t9", status: "done" });
			};
			await ask(
				"Arreglá el total de las devoluciones con descuento y con envío. Respondé siempre en español",
			);
			assert.match(await page.locator("h1").innerText(), /con envío…$/);
			await page.waitForTimeout(500);
			assert.equal(await nudge.count(), 0);
			await ask("Ahora el envío, y por favor respondé en español siempre");
			await nudge.getByText("«Respondé en español siempre»").waitFor();
			await shot(page, "habit");
			await fits(page, "habit");
			await nudge.getByRole("button", { name: "Recordar" }).click();
			await nudge.waitFor({ state: "detached" });
			await page.getByRole("button", { name: "Nueva tarea" }).first().click();
			await page.locator(".carried").getByText("1 preferencia").click();
			const rule = page.getByLabel(/^Editar la preferencia/);
			await rule.waitFor();
			await shot(page, "rules");
			await rule.fill("Respondé en español rioplatense");
			await page.getByLabel("Preferencia nueva").fill("No uses any");
			await page.getByRole("button", { name: "Agregar" }).click();
			await page.keyboard.press("Escape");
			await page.locator(".carried").getByText("2 preferencias").waitFor();
			await box.fill("Seguí");
			await box.press("Enter");
			const sent = await page.evaluate(
				() =>
					window.qa.calls.filter(([n]) => n === "turn_start").at(-1)[1].task
						.prompt,
			);
			assert.equal(
				sent,
				"Seguí\n\nPreferencias de este proyecto:\n- Respondé en español rioplatense\n- No uses any",
			);
			await page
				.locator(".asked summary", { hasText: "2 preferencias" })
				.waitFor();
			// The place where the cursor rested comes back with the project.
			await page.waitForTimeout(700);
			await page.reload();
			await page.waitForFunction(() => document.querySelector(".cm-content"));
			await page.getByText("Lín. 3,").waitFor();
			assert.deepEqual(errors, []);
			await page.close();
		},
		async problems() {
			const { page, errors } = await open(1280, 760, { still: true });
			await page
				.getByRole("button", { name: /Corregir el total/ })
				.first()
				.click();
			await page.keyboard.press("Control+Shift+M");
			const panel = page.locator(".problems");
			// Nothing of the project runs until the person asks.
			await panel.getByText("zod no está instalado").waitFor();
			const ran = () =>
				page.evaluate(
					() => window.qa.calls.filter(([n]) => n === "check_run").length,
				);
			assert.equal(await ran(), 0);
			await panel.getByRole("button", { name: "Comprobar todo" }).click();
			await panel.getByText("TS2322").waitFor();
			assert.match(await panel.locator("header").innerText(), /2 errores/);
			await shot(page, "problems");
			await fits(page, "problems");
			// The queue waits for the tests. Stopping leaves the rest without running.
			await panel
				.locator('[data-state="running"]')
				.getByText("Pruebas")
				.waitFor();
			assert.equal(await panel.locator('[data-state="waiting"]').count(), 1);
			await panel.getByRole("button", { name: "Detener", exact: true }).click();
			await panel
				.locator('[data-state="running"]')
				.waitFor({ state: "detached" });
			assert.equal(await ran(), 2);
			// A failure without a place shows what the tool said.
			await panel
				.getByRole("button", { name: "Comprobar: Compilación en api" })
				.click();
			await panel.locator(".check-output").getByText("linker").waitFor();
			// The place opens in the editor.
			await panel.getByText("TS2322").click();
			await page.getByRole("tab", { name: "refund.ts" }).waitFor();
			await page.locator(".status").getByText("Lín. 6, col. 8").waitFor();
			// Another panel keeps the results, and the tab keeps the number.
			await page.getByRole("tab", { name: "Archivos" }).click();
			await page
				.getByRole("tab", { name: "Problemas del proyecto, 2" })
				.click();
			await panel.getByText("TS2322").waitFor();
			await shot(page, "problems-open");
			// One problem goes to Luma with its place. Nothing is sent.
			await panel
				.getByRole("button", { name: "Pedir a Luma: línea 6 de refund.ts" })
				.click({ force: true });
			await page.locator(".quote").getByText("Tipos · refund.ts:6").waitFor();
			await page.waitForFunction(
				() =>
					document.querySelector(".composer textarea").value ===
					"Arreglá este problema.",
			);
			assert.equal(
				await page.evaluate(() =>
					window.qa.calls.some(([n]) => n === "turn_start"),
				),
				false,
			);
			await shot(page, "problems-ask");
			// The limit chosen in the settings travels with the next task.
			await page.keyboard.press("Control+,");
			await page
				.locator(".settings-nav")
				.getByRole("button", { name: "Modelos y permisos", exact: true })
				.click();
			await shot(page, "settings-budget");
			await fits(page, "settings budget");
			await page.getByRole("button", { name: "US$ 1", exact: true }).click();
			await page.keyboard.press("Escape");
			await page.getByRole("button", { name: "Enviar", exact: true }).click();
			const task = await page.evaluate(
				() => window.qa.calls.find(([n]) => n === "turn_start")[1].task,
			);
			assert.match(task.prompt, /src\/refund\.ts:6:8 TS2322/);
			assert.equal(task.budget, 1);
			assert.deepEqual(errors, []);
		},
		async zen() {
			const { page, errors } = await open(1280, 760, { still: true });
			await page
				.getByRole("button", { name: /Corregir el total/ })
				.first()
				.click();
			await page.locator(".tool .path").last().click();
			await page.locator(".cm-content").waitFor();
			await page.evaluate(() => {
				window.kept = document.querySelector(".cm-editor");
			});
			const main = page.locator(".main");
			const width = () =>
				page
					.locator(".editor")
					.evaluate((e) => e.getBoundingClientRect().width);
			const before = await width();
			await page.locator(".cm-content").click();
			await page.keyboard.press("Control+Shift+Enter");
			assert.equal(await main.getAttribute("data-zen"), "true");
			assert.ok((await width()) > before * 1.5);
			assert.equal(await page.locator("aside:visible").count(), 0);
			assert.equal(await page.locator(".nav:visible").count(), 0);
			assert.equal(await page.locator(".chat").isVisible(), false);
			// The cursor is still where it was, in the same editor.
			await page.keyboard.type("// zen ");
			assert.match(await page.locator(".cm-content").innerText(), /\/\/ zen /);
			await page.mouse.move(640, 400);
			await shot(page, "zen");
			await fits(page, "zen");
			// Closing the search comes first. Then Escape puts everything back.
			await page.keyboard.press("Control+f");
			await page.locator(".cm-search").waitFor();
			await page.keyboard.press("Escape");
			await page.locator(".cm-search").waitFor({ state: "detached" });
			assert.equal(await main.getAttribute("data-zen"), "true");
			await page.keyboard.press("Escape");
			assert.equal(await main.getAttribute("data-zen"), "false");
			assert.equal(await main.getAttribute("data-mode"), "ade");
			// It settles on the same width, even on a busy computer.
			for (let n = 0; n < 20 && Math.abs((await width()) - before) >= 2; n++)
				await page.waitForTimeout(50);
			assert.ok(Math.abs((await width()) - before) < 2);
			// Asking for the project search leaves it too: it needs its panel.
			await page.keyboard.press("Control+Shift+Enter");
			await page.keyboard.press("Control+Shift+f");
			assert.equal(await main.getAttribute("data-zen"), "false");
			assert.ok(
				await page.evaluate(
					() => window.kept === document.querySelector(".cm-editor"),
				),
			);
			assert.deepEqual(errors, []);
			await page.close();
		},
		/** Context and quota, seen before sending. */
		async gauge() {
			const { page, errors } = await open(1280, 760, { still: true });
			const button = page.locator(".gauge-button");
			await button.click();
			await page
				.getByText("Se conoce después de la primera respuesta")
				.waitFor();
			await page.locator(".gauge .usage-limit").first().waitFor();
			await page.keyboard.press("Escape");
			await page
				.getByRole("button", { name: /Corregir el total/ })
				.first()
				.click();
			await page
				.getByRole("button", { name: /Contexto ocupado: 79 %/ })
				.waitFor();
			await page.locator(".composer textarea").fill("a".repeat(400));
			await button.click();
			const panel = page.locator(".gauge");
			await panel.getByText("≈ 134 tokens").waitFor();
			await panel.getByText(/equivale a US/).waitFor();
			assert.match(await panel.innerText(), /158 k\s+de 200 k tokens/);
			await shot(page, "gauge");
			// The quota was asked once although the panel opened twice.
			assert.equal(
				await page.evaluate(
					() => window.qa.calls.filter(([n]) => n === "usage_quota").length,
				),
				1,
			);
			assert.equal(await page.locator(".low-quota").count(), 0);
			await panel.getByRole("button", { name: "Ver uso y límites" }).click();
			await page.locator(".usage-page").waitFor();
			assert.deepEqual(errors, []);
			await page.close();

			const codex = await open(700, 460, {
				still: true,
				prefs: { provider: "codex" },
				codex: true,
			});
			await codex.page.locator(".composer textarea").fill("hola");
			await codex.page.getByText(/Se agotó tu cuota/).waitFor();
			await fits(codex.page, "low quota");
			await shot(codex.page, "gauge-700");
			await codex.page.close();
		},
		async usage() {
			const { page, errors } = await open(1280, 800, { still: true });
			await page.locator(".composer").waitFor();
			await page.getByRole("button", { name: "Uso y límites" }).click();
			await page.locator(".usage-table").waitFor();
			const claude = page.locator(".usage-provider").first();
			assert.match(await claude.innerText(), /Semanal\s+68 % disponible/);
			assert.match(
				await page.locator(".usage-provider").nth(1).innerText(),
				/1 reinicio[\s\S]*Agotada/,
			);
			await page.getByRole("button", { name: "Usado" }).click();
			assert.match(await claude.innerText(), /Semanal\s+32 % usado/);
			await page.getByRole("button", { name: "Disponible" }).click();
			await shot(page, "usage-1");
			// The parts, the providers and the models all add up to the same total.
			const sums = await page.evaluate(() => {
				const parts = (q) =>
					[...document.querySelectorAll(q)].reduce(
						(n, e) =>
							n +
							Number.parseFloat(
								e.textContent.replace(/[\s%<]/g, "").replace(",", "."),
							),
						0,
					);
				return [
					parts(".usage-legend small"),
					parts(".usage-ranking li > small"),
					parts(".usage-table td:last-child"),
				];
			});
			for (const n of sums) assert.ok(Math.abs(n - 100) < 0.5, `${sums}`);
			const hero = page.locator(".usage-hero strong");
			const month = await hero.innerText();
			await page.locator(".usage-columns").hover();
			await page.locator(".usage-tip").waitFor();
			await shot(page, "usage-2");
			for (const [name, count] of [
				["7 días", 7],
				["90 días", 90],
				["Todo", 31],
			]) {
				await page
					.getByRole("button", { name: new RegExp(`(^|· )${name}$`) })
					.click();
				assert.notEqual(await hero.innerText(), month);
				const bars = await page.locator(".usage-columns i").count();
				assert.ok(Math.abs(bars - count) < 2, `${bars} columns in ${name}`);
			}
			await page.locator(".usage-year").scrollIntoViewIfNeeded();
			await shot(page, "usage-3");
			await fits(page, "usage");
			assert.deepEqual(errors, []);
			await page.close();
			const small = await open(700, 460, {
				still: true,
				prefs: { theme: "light" },
			});
			await small.page.locator(".composer").waitFor();
			await small.page.keyboard.press("Control+,");
			await small.page
				.locator(".settings-nav")
				.getByRole("button", { name: "Uso y límites" })
				.click();
			await small.page.locator(".usage-table").waitFor();
			await fits(small.page, "small usage");
			await shot(small.page, "usage-700");
			await small.page.close();
		},
		async dialog() {
			const { page, errors } = await open(700, 460, { still: true });
			await page.locator(".composer").waitFor();
			await page.keyboard.press("Control+,");
			await page.locator("dialog[open]").waitFor();
			await page.keyboard.press("Control+p");
			assert.equal(await page.locator("dialog[open]").count(), 1);
			await page.keyboard.press("Escape");
			await page.locator("dialog[open]").waitFor({ state: "detached" });
			await fits(page, "close settings");
			assert.deepEqual(errors, []);
			await page.close();
		},
	};
}
