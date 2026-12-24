// Drives the real Windows window through WebView2's debugging port.
// Needs a build with the `qa` feature: `npm run cargo -- build --release --features qa`.
// COVALOS_QA_X and COVALOS_QA_Y choose the screen; the window never takes the keyboard.
// `--turn` also runs one real Claude Code task in the temporary project (it uses the account).
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import {
	copyFileSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { chromium } from "playwright-core";

const target = process.env.CARGO_TARGET_DIR ?? "src-tauri/target";
assert.equal(process.env.COVALOS_QA_X, "1920");
assert.equal(process.env.COVALOS_QA_Y, "313");
const fixture = process.argv.includes("--fixture");
const turn = process.argv.includes("--turn") || fixture;
assert.ok(!(fixture && process.argv.includes("--turn")));
const out = resolve(fixture ? ".qa/local-desktop" : ".qa/native-desktop");
const pause = (ms) => new Promise((done) => setTimeout(done, ms));

mkdirSync(out, { recursive: true });
const runDir = mkdtempSync(join(out, "run-"));
const exe = join(runDir, "covalos-qa.exe");
copyFileSync(join(target, "release/covalos-desktop.exe"), exe);

const project = mkdtempSync(join(tmpdir(), "covalos-qa-"));
const git = (...args) =>
	execFileSync("git", args, { cwd: project, stdio: "ignore" });
mkdirSync(join(project, "src"));
writeFileSync(join(project, "src/total.ts"), "export const total = 1;\r\n");
writeFileSync(
	join(project, "src/uso.ts"),
	'import { total } from "./total";\r\nexport const doble = total * 2;\r\n',
);
writeFileSync(join(project, "README.md"), "# Tienda\n");
git("init", "-q");
git("add", ".");
git(
	"-c",
	"user.name=qa",
	"-c",
	"user.email=qa@example.test",
	"commit",
	"-qm",
	"base",
);

/** Runs in the page: six changes of mode and the longest frame of each. */
const changes = async () => {
	const editor = document.querySelector(".cm-editor");
	const long = [];
	const watch = new PerformanceObserver((l) => {
		for (const e of l.getEntries()) {
			const end = e.startTime + e.duration;
			long.push({
				at: Math.round(e.startTime),
				ms: Math.round(e.duration),
				render: Math.round(end - e.renderStart),
				style: Math.round(end - e.styleAndLayoutStart),
				scripts: e.scripts.map((s) => `${s.invoker} ${Math.round(s.duration)}`),
			});
		}
	});
	watch.observe({ type: "long-animation-frame" });
	const each = [];
	for (let i = 0; i < 6; i++) {
		const gaps = [];
		let on = true;
		let last = 0;
		const tick = (t) => {
			if (last) gaps.push([t - last, t]);
			last = t;
			if (on) requestAnimationFrame(tick);
		};
		requestAnimationFrame(tick);
		await new Promise((r) => setTimeout(r, 120));
		const from = performance.now();
		document.querySelector('.modes [aria-pressed="false"]').click();
		await new Promise((r) => setTimeout(r, 480));
		on = false;
		const [ms, at] = gaps.reduce((a, b) => (b[0] > a[0] ? b : a));
		each.push({
			to: document.querySelector(".main").dataset.mode,
			worstMs: Math.round(ms),
			endsAt: Math.round(at - from),
			over20ms: gaps.filter(([g]) => g > 20).length,
		});
	}
	watch.disconnect();
	return {
		same: editor === document.querySelector(".cm-editor"),
		each,
		long,
	};
};

async function exercise(reopen) {
	const port = 20000 + Math.floor(Math.random() * 20000);
	const started = performance.now();
	const app = spawn(exe, [], {
		windowsHide: true,
		env: {
			...process.env,
			COVALOS_QA_OPEN: project,
			COVALOS_QA_ASK_WRITE: turn ? "1" : "0",
			COVALOS_QA_FIXTURE: fixture ? "1" : undefined,
			WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
		},
	});
	let stderr = "";
	app.stderr.on("data", (d) => {
		stderr += d;
	});
	// Reports every window owner that was in front while the test ran.
	const watch = spawn(
		"powershell.exe",
		[
			"-NoProfile",
			"-Command",
			`Add-Type -Namespace Q -Name W -MemberDefinition '[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();[DllImport("user32.dll")]public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);[DllImport("user32.dll")]public static extern short GetAsyncKeyState(int k);'
$id=[uint32]0; $n=0; $when=""; $t=[Diagnostics.Stopwatch]::StartNew()
while(Get-Process -Id ${app.pid} -ErrorAction SilentlyContinue){ [void][Q.W]::GetWindowThreadProcessId([Q.W]::GetForegroundWindow(),[ref]$id); if($id -eq ${app.pid}){$n++; if($n -le 3){$when+=" $($t.ElapsedMilliseconds)ms/click=$([Q.W]::GetAsyncKeyState(1) -ne 0)"}}; Start-Sleep -Milliseconds 25 }
"$when front=$n"`,
		],
		{ windowsHide: true },
	);
	let front = "";
	watch.stdout.on("data", (d) => {
		front += d;
	});
	const closed = new Promise((done) => app.on("exit", done));
	const watched = new Promise((done) => watch.on("exit", done));

	let browser;
	const report = {};
	try {
		const endpoint = `http://127.0.0.1:${port}`;
		for (let i = 0; ; i++) {
			if (app.exitCode !== null) throw Error(`exit ${app.exitCode}: ${stderr}`);
			if (i > 200) throw Error("the window never opened");
			try {
				const pages = await (await fetch(`${endpoint}/json/list`)).json();
				if (pages.some((p) => p.type === "page")) break;
			} catch {}
			await pause(50);
		}
		browser = await chromium.connectOverCDP(endpoint, { timeout: 5000 });
		const page = browser.contexts()[0].pages()[0];
		page.setDefaultTimeout(8000);
		const errors = [];
		page.on("pageerror", (e) => errors.push(e.message));
		page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
		const shot = (name) => page.screenshot({ path: join(out, `${name}.png`) });

		await page.locator(".composer").waitFor();
		report.readyMs = Math.round(performance.now() - started);
		report.view = await page.evaluate(() => [
			innerWidth,
			innerHeight,
			devicePixelRatio,
		]);
		await page.evaluate(() => document.fonts.ready);
		if (reopen) {
			// Luma greets in Chat; what was open waits in Code.
			await page.locator('.home[data-greeting="true"]').waitFor();
			await shot("greeting");
			if (turn) {
				await page.locator(".task").first().click();
				await page.getByRole("button", { name: "Turno restaurado" }).waitFor();
			}
			await page.locator('.modes [aria-pressed="false"]').click();
			await page
				.getByRole("tab", { name: "total.ts", selected: true })
				.waitFor();
			await page.waitForFunction(() =>
				document
					.querySelector(".cm-content")
					?.textContent.includes("total = 3"),
			);
			await page
				.getByRole("tab", { name: /Cambios/, selected: true })
				.waitFor();
			await page.locator(".change").first().waitFor();
			await shot("reopened");
			await pause(1500);
			report.modes = await page.evaluate(changes);
			// The map, read from the real disk.
			await page
				.getByRole("button", { name: "Mapa del proyecto", exact: true })
				.click();
			await page.locator(".net-field, .map-wait:not([role])").waitFor();
			await pause(900);
			await shot("graph");
			report.map = await page.locator(".map-top small").innerText();
			report.reopened = true;
			// Only the first time ever does Windows prepare the shaders; it keeps them on disk.
			const worst = Math.max(...report.modes.each.map((e) => e.worstMs));
			assert.ok(worst < 50, `a change of mode froze ${worst} ms`);
		} else {
			await shot("home");

			// Luma floating in the real WebView.
			report.fps = await page.evaluate(
				() =>
					new Promise((done) => {
						const at = [];
						const step = (t) => {
							at.push(t);
							if (t - at[0] < 4000) return requestAnimationFrame(step);
							const gaps = at.slice(1).map((v, i) => v - at[i]);
							done({
								average: Math.round((gaps.length * 1000) / (at.at(-1) - at[0])),
								worstMs: Math.round(Math.max(...gaps)),
								over20ms: gaps.filter((g) => g > 20).length,
								frames: gaps.length,
							});
						};
						requestAnimationFrame(step);
					}),
			);

			// Reads, edits and saves through the real commands, keeping Windows line endings.
			await page
				.getByRole("button", { name: "Editor junto a la conversación" })
				.click();
			await page
				.getByRole("treeitem", { name: "src" })
				.or(page.getByText("src", { exact: true }))
				.first()
				.click();
			await page.getByText("total.ts", { exact: true }).first().click();
			const editor = page.locator(".cm-content");
			await editor.waitFor();
			await editor.click();
			await page.keyboard.press("Control+End");
			await page.keyboard.type("export const tax = 2;\n");
			await page.keyboard.press("Control+s");
			const file = join(project, "src/total.ts");
			for (
				let i = 0;
				i < 60 && !readFileSync(file, "utf8").includes("tax");
				i++
			)
				await pause(50);
			assert.equal(
				readFileSync(file, "utf8"),
				"export const total = 1;\r\nexport const tax = 2;\r\n",
			);

			// A change made outside appears alone.
			const wrote = performance.now();
			writeFileSync(file, "export const total = 3;\r\n");
			await page.waitForFunction(() =>
				document.querySelector(".cm-content").textContent.includes("total = 3"),
			);
			report.outsideChangeMs = Math.round(performance.now() - wrote);

			// The mode changes in the real WebView without creating the editor again.
			if (process.argv.includes("--usage")) {
				// Reads the counters of this computer and asks each program for its quota. No tokens.
				const from = performance.now();
				await page.getByRole("button", { name: "Uso y límites" }).click();
				await page.locator(".usage-table").waitFor({ timeout: 60_000 });
				report.usageMs = Math.round(performance.now() - from);
				await page.getByText(/^Actualizado a las/).waitFor({ timeout: 40_000 });
				report.usageAllMs = Math.round(performance.now() - from);
				report.quotas = await page
					.locator(".usage-provider")
					.evaluateAll((all) =>
						all.map((e) => e.textContent.replace(/\s+/g, " ")),
					);
				await shot("usage");
				await page.locator(".usage-year").scrollIntoViewIfNeeded();
				await shot("usage-end");
				await page.keyboard.press("Escape");
			}
			// Whatever the steps before left pending is not part of a change of mode.
			await pause(1500);
			// `--trace` records what every process of the engine does meanwhile.
			const trace = process.argv.includes("--trace") && {
				cdp: await browser.newBrowserCDPSession(),
				events: [],
			};
			if (trace) {
				trace.cdp.on("Tracing.dataCollected", (d) =>
					trace.events.push(...d.value),
				);
				await trace.cdp.send("Tracing.start", {
					traceConfig: {
						includedCategories: [
							"toplevel",
							"cc",
							"gpu",
							"viz",
							"blink",
							"devtools.timeline",
							"disabled-by-default-gpu.service",
							"disabled-by-default-skia",
							"disabled-by-default-skia.gpu",
							"disabled-by-default-skia.shaders",
							"__metadata",
						],
					},
				});
			}
			report.modes = await page.evaluate(changes);
			if (trace) {
				const ended = new Promise((done) =>
					trace.cdp.once("Tracing.tracingComplete", done),
				);
				await trace.cdp.send("Tracing.end");
				await ended;
				writeFileSync(".qa/trace.json", JSON.stringify(trace.events));
			}
			assert.ok(report.modes.same);
			await page.keyboard.press("Control+e");
			await pause(400);
			await shot("ide");
			await page.keyboard.press("Control+e");
			await pause(400);
			await page.locator(".cm-content").click();

			// Search, symbols and definition through the real index.
			await page.keyboard.press("Control+Shift+f");
			await page
				.getByLabel("Buscar en archivos", { exact: true })
				.fill("doble");
			await page.locator(".search-results button").last().click();
			await page.getByRole("tab", { name: "uso.ts", selected: true }).waitFor();
			await page.keyboard.press("Control+Shift+o");
			await page.locator(".symbol-list button", { hasText: "doble" }).waitFor();
			await shot("symbols");
			await page.keyboard.press("Escape");
			await page.keyboard.press("Control+g");
			await page.getByRole("textbox", { name: "Ir a la línea" }).fill("2:22");
			await page.keyboard.press("Enter");
			await page.keyboard.press("F12");
			await page
				.getByRole("tab", { name: "total.ts", selected: true })
				.waitFor();
			await shot("definition");
			report.navigation = true;
			await page.getByRole("tab", { name: /Cambios/ }).click();
			await page.locator(".change").first().click();
			await page.locator(".cm-deletedChunk").waitFor();
			await shot("compare");
			if (process.argv.includes("--terminal")) {
				await page
					.getByRole("button", { name: "Terminal", exact: true })
					.click();
				const shell = page.locator(".terminal-host .xterm-helper-textarea");
				await shell.waitFor({ state: "attached" });
				await page.waitForFunction(
					() =>
						document.querySelector(".console-bar small")?.textContent === "",
				);
				await shell.focus();
				const probe = join(project, "terminal-check.txt");
				await page.keyboard.insertText(
					"Set-Content -LiteralPath ./terminal-check.txt -Value (21 * 2) -Encoding ascii; Write-Output 'Terminal de Covalos'",
				);
				await page.keyboard.press("Enter");
				for (let i = 0; i < 100 && !existsSync(probe); i++) await pause(100);
				await pause(250);
				await shot("terminal");
				assert.equal(readFileSync(probe, "utf8").trim(), "42");
				// A program that fails in the terminal, and the same one as the project's test.
				const broken = join(project, "falla.cjs");
				const manifest = join(project, "package.json");
				const had = existsSync(manifest) && readFileSync(manifest);
				writeFileSync(broken, '\n\nthrow new Error("se corto");\n');
				writeFileSync(manifest, '{"scripts":{"test":"node falla.cjs"}}');
				await shell.focus();
				await page.keyboard.insertText("node falla.cjs");
				await page.keyboard.press("Enter");
				await page.getByRole("tab", { name: /Problemas del proyecto/ }).click();
				const panel = page.locator(".problems");
				await panel
					.locator(".problem-group", { hasText: "Ejecución" })
					.getByText("Error: se corto")
					.waitFor();
				await panel.getByRole("button", { name: "Comprobar: Pruebas" }).click();
				await panel
					.locator('[data-state="bad"]')
					.getByText("Error: se corto")
					.waitFor();
				await shot("problems");
				report.problems = await panel.locator("header p").textContent();
				if (had) writeFileSync(manifest, had);
				else rmSync(manifest);
				rmSync(broken);
				await page.getByRole("tab", { name: /Cambios/ }).click();
				await page.getByRole("button", { name: "Ocultar terminal" }).click();
				await page
					.getByRole("button", { name: "Terminal", exact: true })
					.click();
				await page.getByRole("button", { name: "Cerrar terminal" }).click();
				report.terminal = true;
			}
			if (process.argv.includes("--web")) {
				// A site of this computer, with an error of its own, inside the real window.
				const site = createServer((_, answer) => {
					answer.setHeader("content-type", "text/html; charset=utf-8");
					answer.end(
						'<!doctype html><title>Tienda</title><style>body{font:16px system-ui;padding:28px;background:#fbf8f1}button{padding:12px 20px}</style><h1>Tu pedido</h1><button id="total">Devolver total</button><script>setTimeout(()=>{throw new Error("stock no existe")},60)</script>',
					);
				});
				await new Promise((done) => site.listen(0, "127.0.0.1", done));
				try {
					const address = `127.0.0.1:${site.address().port}`;
					await page.keyboard.press("Control+Shift+B");
					const web = page.locator(".web");
					await web.getByLabel("Dirección").fill(address);
					await page.keyboard.press("Enter");
					await web.locator(".web-failures").getByText("1").first().waitFor();
					const frame = page.frames().find((f) => f.url().includes(address));
					// The page can reach neither the commands of Covalos nor its window.
					report.isolated = await frame.evaluate(async () => {
						const call = (init) =>
							fetch("http://ipc.localhost/boot", init).then(
								async (r) => `${r.status} ${(await r.text()).slice(0, 80)}`,
								() => "blocked",
							);
						let parent = "open";
						try {
							void window.parent.document.title;
						} catch {
							parent = "blocked";
						}
						return {
							internals: Object.keys(window.__TAURI_INTERNALS__ ?? {}),
							// With whatever the engine left there, a command must still be refused.
							command: await Promise.race([
								Promise.resolve()
									.then(() => window.__TAURI_INTERNALS__.invoke("boot"))
									.then(
										(v) => `answered ${JSON.stringify(v).slice(0, 80)}`,
										(e) => `refused: ${e}`,
									),
								new Promise((r) => setTimeout(() => r("no answer"), 1500)),
							]),
							invoke: typeof window.__TAURI__,
							parent,
							ipc: await call({ method: "POST", body: "{}" }),
							bare: await call({}),
						};
					});
					await web
						.getByRole("button", { name: "Señalar un elemento" })
						.click();
					await frame.locator("#total").click();
					await web.locator(".web-card").getByText("button#total").waitFor();
					await shot("web");
					await web.getByRole("button", { name: "Móvil" }).click();
					report.phone = await frame.evaluate(() => innerWidth);
					await page.keyboard.press("Control+Shift+B");
					// The error that the test page throws is its own.
					for (let i = errors.length; i--; )
						if (
							/stock no existe|ipc\.localhost|status of (500|405)/.test(
								errors[i],
							)
						)
							errors.splice(i, 1);
				} finally {
					site.closeAllConnections();
					site.close();
				}
				assert.equal(report.phone, 390);
				assert.ok(!report.isolated.command.startsWith("answered"));
			}

			if (turn) {
				// Following a tool must never steal the editor within four seconds of typing.
				await pause(4100);
				const seen = { live: false, before: false };
				// Counts how many times the text of the editor grew while the agent wrote.
				await page.evaluate(() => {
					window.grew = 0;
					let last = 0;
					new MutationObserver(() => {
						if (!document.querySelector(".cm-luma")) return;
						const now =
							document.querySelector(".cm-content").textContent.length;
						if (now > last) window.grew++;
						last = now;
					}).observe(document.body, {
						childList: true,
						subtree: true,
						characterData: true,
					});
				});
				if (fixture)
					await page.locator('.composer input[type="file"]').setInputFiles({
						name: "captura.png",
						mimeType: "image/png",
						buffer: readFileSync(join(out, "home.png")),
					});
				await page
					.locator(".composer textarea")
					.fill(
						"Usá Write una vez para crear src/descuento.ts con una función descuento(precio, porcentaje) de 6 líneas en TS. No ejecutes comandos ni toques otros archivos. Respondé solo listo.",
					);
				await page.keyboard.press("Enter");
				const made = join(project, "src/descuento.ts");
				for (
					const end = Date.now() + 120_000;
					Date.now() < end;
					await pause(40)
				) {
					const permission = page.locator(".permission");
					if ((await permission.count()) && !report.approved) {
						const tool = await permission.getAttribute("data-tool");
						if (tool !== "Write") {
							await permission.getByText("Rechazar").click();
							continue;
						}
						const input = JSON.parse(
							await permission.locator("details pre").textContent(),
						);
						assert.equal(
							await permission.locator("bdi").textContent(),
							"src/descuento.ts",
						);
						assert.equal(
							await page.locator(".permission > pre").textContent(),
							input.content,
						);
						assert.equal(
							resolve(project, input.file_path).toLowerCase(),
							made.toLowerCase(),
						);
						assert.equal(typeof input.content, "string");
						assert.ok(!existsSync(made));
						await pause(260);
						await shot("turn-permission");
						await permission.getByText("Permitir una vez").click();
						report.approved = true;
					}
					if (await page.locator(".cm-luma").count()) {
						seen.before ||= !existsSync(made);
						if (!seen.live) {
							await shot("turn-live");
							// Changing the mode must not interrupt what is being written.
							report.whileWriting = await page.evaluate(async () => {
								const editor = document.querySelector(".cm-editor");
								const main = document.querySelector(".main");
								const from = main.dataset.mode;
								const seen = [];
								for (let i = 0; i < 2; i++) {
									document
										.querySelector('.modes [aria-pressed="false"]')
										.click();
									await new Promise((r) => setTimeout(r, 40));
									seen.push(main.dataset.mode);
								}
								return {
									same: editor === document.querySelector(".cm-editor"),
									changed: seen[0] !== from && seen[1] === from,
									writing: !!document.querySelector(".cm-luma"),
								};
							});
						}
						seen.live = true;
					}
					if (
						await page
							.locator(
								".composer [data-mood=done],.composer [data-mood=waiting],.review-link",
							)
							.count()
					)
						break;
				}
				await shot("turn-done");
				report.steps = await page.evaluate(() => window.grew);
				report.turn = { ...seen, file: existsSync(made) };
				if (fixture) {
					// The turn is seen again from what the journal kept, with the disk untouched.
					await page.getByRole("button", { name: "Repetir el turno" }).click();
					const replay = page.locator("dialog.replay, .replay").first();
					await replay.waitFor();
					await pause(1200);
					await shot("replay");
					report.replay = (await replay.innerText()).includes("descuento");
					await page.keyboard.press("Escape");
					await replay.waitFor({ state: "detached" });
					assert.ok(report.replay && existsSync(made));
				}
				if (existsSync(made)) {
					await page
						.getByRole("button", { name: "Deshacer lo que hizo Luma" })
						.click();
					await page
						.locator("dialog.review")
						.getByText("src/descuento.ts", { exact: false })
						.first()
						.waitFor();
					await shot("turn-restore");
					report.checkpoint = await page
						.locator(".review-file small")
						.allTextContents();
					assert.deepEqual(report.checkpoint, ["Creado · Disponible"]);
					await page
						.getByRole("button", { name: "Deshacer cambios (1)" })
						.click();
					await page
						.getByText("Creado · Restaurado")
						.waitFor()
						.catch(async (error) => {
							report.removed = !existsSync(made);
							await shot("restore-error");
							throw error;
						});
					await page
						.locator(".tab", { hasText: "descuento.ts" })
						.waitFor({ state: "detached" });
					assert.equal(existsSync(made), false);
					report.restored = true;
					assert.equal(
						readFileSync(file, "utf8"),
						"export const total = 3;\r\n",
					);
					await shot("turn-restored");
					await page
						.getByRole("button", { name: "Cerrar", exact: true })
						.click();
				}
				assert.deepEqual(report.whileWriting, {
					same: true,
					changed: true,
					writing: true,
				});
				// The restored file is gone, and its neighbour took its place.
				await page.getByRole("tab", { name: "total.ts" }).click();
				assert.deepEqual(report.turn, { live: true, before: true, file: true });
				assert.ok(report.approved, "expected one-time permission");
				assert.ok(report.restored);
			}
		}
		assert.deepEqual(errors, []);
		await page
			.getByRole("button", { name: "Cerrar Covalos", exact: true })
			.click()
			.catch(() => {});
		await Promise.race([closed, pause(3000)]);
		assert.notEqual(app.exitCode, null, "no cerró desde el control propio");
	} catch (e) {
		// What the window showed when it failed.
		await browser
			?.contexts()[0]
			?.pages()[0]
			?.screenshot({ path: join(out, "failure.png") })
			.catch(() => {});
		throw e;
	} finally {
		await browser?.close().catch(() => {});
		// Only the process spawned by this fixture may be stopped on failure.
		report.closedAlone = app.exitCode !== null;
		report.exitCode = app.exitCode;
		if (!report.closedAlone) {
			app.kill();
			await closed;
		}
		await watched;
		report.framesInFront = Number(front.split("front=")[1]);
		if (report.framesInFront) report.tookFocus = front.trim();
		console.log(JSON.stringify(report, null, 2));
	}
	assert.ok(report.closedAlone, "the window did not close when asked");
	assert.equal(report.framesInFront, 0, "the test window took the keyboard");
}
// WebView2 keeps profile files open briefly after the window exits.
async function cleanup(dir, root) {
	assert.equal(dirname(resolve(dir)), resolve(root));
	for (let attempt = 0; ; attempt++) {
		try {
			rmSync(dir, { recursive: true, force: true });
			return;
		} catch (error) {
			if (
				attempt >= 48 ||
				!["EPERM", "EBUSY", "ENOTEMPTY", "EACCES"].includes(error.code)
			)
				throw error;
			await pause(250);
		}
	}
}
try {
	await exercise(false);
	await exercise(true);
} finally {
	await Promise.all([cleanup(project, tmpdir()), cleanup(runDir, out)]);
}
console.log("ok   native");
