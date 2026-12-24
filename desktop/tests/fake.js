// Runs inside the page. Only the Tauri boundary is simulated; the app bundle is the real one.
export function fake({
	prefs,
	version,
	open = true,
	ready = true,
	additionalProviders = [],
	codex = false,
	completed = false,
}) {
	// A reload keeps what the window saved, as the real one does.
	if (!localStorage.getItem("covalos.ui.1"))
		localStorage.setItem("covalos.ui.1", JSON.stringify(prefs));
	const callbacks = new Map();
	let next = 1;
	const files = {
		"src/refund.ts":
			'import type { Order } from "./order";\n\n/** Total to give back, in cents. */\nexport function refund(order: Order, items: string[]) {\n\tconst lines = order.lines.filter((l) => items.includes(l.id));\n\tconst total = lines.reduce((sum, l) => sum + l.price, 0);\n\treturn total;\n}\n',
		"src/order.ts":
			"export type Line = { id: string; price: number; quantity: number };\nexport type Order = { id: string; lines: Line[]; discount: number };\n",
		"README.md": "# Tienda\n\nCálculo de devoluciones.\n",
		"package.json": '{\n\t"name": "tienda",\n\t"type": "module"\n}\n',
	};
	const base = { ...files };
	if (completed)
		files["src/refund.ts"] = files["src/refund.ts"].replace(
			"l.price, 0",
			"l.price * l.quantity, 0",
		);
	const hash = (t) => `${t.length}:${t.slice(-40)}`;
	const calls = [];
	let sink;
	let index = 0;
	const threads = [
		["t1", "Corregir el total de las devoluciones", "claude-code", "done"],
		["t2", "Agregar prueba para descuentos", "codex", "failed"],
		["t3", "Explicar el módulo de pedidos", "claude-code", "stopped"],
	].map(([id, title, provider, status], i) => ({
		id,
		title,
		provider,
		status,
		settled: id === "t3",
		parent: null,
		last: i ? title : "Ahora probalo con dos cupones",
		updatedAt: Date.now() - (i * 50 + 4) * 60000,
	}));
	const others = [
		[
			"o1",
			"Ordenar el catálogo por precio",
			"claude-code",
			"running",
			"Barra Norte",
			2,
		],
		[
			"o2",
			"Checklist de mejoras de la web",
			"codex",
			"done",
			"estudio-web",
			190,
		],
		[
			"o3",
			"Migrar los pedidos viejos",
			"claude-code",
			"done",
			"Barra Norte",
			3200,
		],
		[
			"o4",
			"Revisar el envío de correos",
			"codex",
			"stopped",
			"estudio-web",
			5900,
		],
	].map(([id, title, provider, status, project, minutes]) => ({
		id,
		title,
		provider,
		status,
		project,
		settled: minutes > 1000,
		workspace: project,
		updatedAt: Date.now() - minutes * 60000,
	}));
	const messages = {
		t1: [
			["user", "El total ignora la cantidad. Corregilo."],
			["agent", "Reviso `src/refund.ts` y el tipo de cada línea."],
			["tool", "Read\nsrc/refund.ts", "src/refund.ts"],
			["tool", "Read\nsrc/order.ts", "src/order.ts"],
			["tool", "Edit\nsrc/refund.ts", "src/refund.ts"],
			["tool", "Bash\nnpm test -- refund"],
			[
				"agent",
				"Corregí el cálculo:\n\n- Ahora multiplica **precio por cantidad**.\n- El descuento queda sin cambios.\n\n```\nsum + l.price * l.quantity\n```",
			],
			["usage", "12840\n612\n43100\n158000\n200000"],
		],
		t2: [
			["user", "Agregá una prueba para el descuento."],
			["error", "Codex reported an error\nusage limit reached"],
		],
	};
	const view = {
		epoch: 1,
		workspace: { id: "w1", name: "tienda", path: "C:\\proyectos\\tienda" },
		threads,
		others,
		live: true,
	};
	let maximized = false;
	const folders = new Set(["src"]);
	let terminal;
	const handlers = {
		local_completion: ({ text, cursor }) => {
			const prefix = text.slice(0, cursor).split("\n").pop().trimStart();
			return prefix.length >= 3
				? (text
						.split("\n")
						.map((row) => row.trimStart())
						.find((row) => row.startsWith(prefix) && row.length > prefix.length)
						?.slice(prefix.length) ?? null)
				: null;
		},
		luma_completion: () => " // sugerencia solicitada",
		project_search: async ({ query, definition, caseSensitive }) => {
			// Long enough to be cancelled, also on a busy machine.
			await new Promise((done) => setTimeout(done, window.qa.searchDelay ?? 0));
			const hits = [];
			for (const [path, body] of Object.entries(files)) {
				body.split("\n").forEach((text, i) => {
					const start = caseSensitive
						? text.indexOf(query)
						: text.toLowerCase().indexOf(query.toLowerCase());
					if (
						start !== -1 &&
						(!definition ||
							/\b(type|function|class|const)\s+$/.test(text.slice(0, start)))
					)
						hits.push({
							path,
							line: i + 1,
							column: start + 1,
							text,
							length: query.length,
						});
				});
			}
			return { hits, truncated: false };
		},
		search_cancel: () => null,
		checks_list: () => ({
			checks: [
				["types", "", "tsc --noEmit"],
				["tests", "", "npm run test"],
				["build", "api", "cargo check"],
			].map(([kind, folder, command]) => ({
				id: `${kind}:${folder}`,
				kind,
				folder,
				command,
			})),
			issues: [
				{
					kind: "deps",
					path: "package.json",
					line: 2,
					column: 1,
					warning: false,
					message: "zod no está instalado. Corré npm install en la terminal.",
				},
			],
		}),
		check_run: async ({ id }) => {
			const answer = (issues, output, ok = !issues.length) => ({
				ok,
				stopped: false,
				millis: 1840,
				issues,
				truncated: false,
				output,
			});
			if (id.startsWith("types")) {
				if (window.qa.holdTypes)
					await new Promise((r) => {
						window.qa.releaseTypes = r;
					});
				else await new Promise((r) => setTimeout(r, 250));
				const at = { kind: "types", path: "src/refund.ts", column: 8 };
				return answer(
					[
						{
							...at,
							line: 6,
							warning: false,
							message:
								"TS2322: Type 'string' is not assignable to type 'number'.",
						},
						{ ...at, line: 5, warning: true, message: "'lines' sin usar." },
					],
					"src/refund.ts(6,8): error TS2322",
				);
			}
			if (id.startsWith("build"))
				return answer([], "error: linker `x` no", false);
			if (window.qa.fastTests && id.startsWith("tests"))
				return answer([], "ok");
			// The tests last until they are stopped.
			return new Promise((done) => {
				window.qa.stopCheck = () =>
					done({ ...answer([], ""), ok: false, stopped: true });
			});
		},
		check_stop: () => window.qa.stopCheck?.(),
		web_targets: () => ({
			starts: [{ folder: "", command: "npm run dev" }],
			ports: [5173],
		}),
		run_issues: ({ text }) =>
			text.includes("TypeError")
				? [
						{
							kind: "run",
							path: "src/order.ts",
							line: 2,
							column: 1,
							warning: false,
							message: "TypeError: order is undefined",
						},
					]
				: [],
		terminal_open: ({ id, channel }) => {
			const emit = callbacks.get(
				channel.id ?? Number(String(channel).split(":").pop()),
			);
			let i = 0;
			terminal = {
				id,
				send: (data) => emit({ index: i++, message: { data, exit: false } }),
			};
			terminal.send("PS C:\\proyectos\\tienda> ");
			window.qa.output = terminal.send;
		},
		terminal_write: ({ id, data }) => {
			if (id === terminal?.id) terminal.send(data);
		},
		terminal_resize: () => null,
		terminal_close: ({ id }) => {
			if (id === terminal?.id) terminal = undefined;
		},
		window_action: ({ action }) => {
			if (action === "toggle") maximized = !maximized;
			return maximized;
		},
		boot: () => ({
			version,
			providers: [
				{ key: "claude-code", label: "Claude Code", ready },
				{ key: "codex", label: "OpenAI Codex", ready: codex },
				...additionalProviders,
			],
			recent: open ? [view.workspace] : [],
			view: open ? view : null,
		}),
		subscribe: ({ channel }) => {
			sink = callbacks.get(
				channel.id ?? Number(String(channel).split(":").pop()),
			);
		},
		guard: () => null,
		workspace_pick: () => view,
		project_pick: () => "C:\\proyectos",
		project_cancel: () => null,
		project_create: ({ source, name }) => ({
			...view,
			epoch: ++view.epoch,
			workspace: {
				id: "nuevo",
				name: name || (source.kind === "github" ? source.repo : "proyectos"),
				path: "C:\\proyectos",
			},
			threads: [],
		}),
		github_accounts: () => ({ login: "ana", orgs: ["estudio"] }),
		github_repos: ({ owner }) => [
			{
				name: owner === "ana" ? "panel" : "sitio",
				description: "Repositorio de prueba",
				updatedAt: new Date(Date.now() - 72e6).toISOString(),
			},
		],
		project_marks: () => ({
			w1: "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCA4IDgiPjxyZWN0IHdpZHRoPSI4IiBoZWlnaHQ9IjgiIHJ4PSIyIiBmaWxsPSIjZTU0Ii8+PC9zdmc+",
		}),
		github_items: ({ kind }) =>
			kind === "issue"
				? []
				: [
						{
							number: 12,
							title: "Redondear al final",
							url: "https://github.com/ana/tienda/pull/12",
							updatedAt: new Date().toISOString(),
							author: { login: "ana" },
							isDraft: true,
						},
					],
		github_open: ({ number }) => {
			window.qa.opened = number;
			return null;
		},
		project_graph: () =>
			window.qa.graph ?? {
				files: [],
				links: [],
				about: [],
				names: [],
				partial: false,
			},
		cli_updates: () => window.qa.updates ?? [],
		cli_update: ({ tool }) => {
			window.qa.updated = tool;
			return "0.180.0";
		},
		workspace_select: ({ id }) => {
			const project =
				others.find((t) => t.workspace === id)?.project ?? "tienda";
			return {
				...view,
				epoch: ++view.epoch,
				workspace: { id, name: project, path: `C:\\proyectos\\${project}` },
				threads:
					id === "w1" ? threads : others.filter((t) => t.workspace === id),
			};
		},
		tree_apply: ({ action: { kind, path, to } }) => {
			if (path.includes("..") || to?.includes("..")) throw "Ruta inválida";
			if (kind === "file") files[path] = "";
			if (kind === "folder") folders.add(path);
			if (kind === "move") {
				files[to] = files[path];
				delete files[path];
			}
			if (kind === "trash") {
				delete files[path];
				folders.delete(path);
			}
		},
		files_list: ({ dir }) =>
			[...folders, ...Object.keys(files).sort()]
				.filter((p) => p.slice(0, Math.max(0, p.lastIndexOf("/"))) === dir)
				.map((path) => ({
					path,
					name: path.split("/").pop(),
					dir: folders.has(path),
				})),
		files_index: () => Object.keys(files),
		file_read: ({ path }) => {
			if (!(path in files)) throw "El archivo ya no existe.";
			return {
				path,
				text: files[path],
				hash: hash(files[path]),
				readOnly: null,
			};
		},
		file_save: ({ path, text, base }) => {
			if (hash(files[path]) !== base) throw "conflict";
			files[path] = text;
			return hash(text);
		},
		changes_list: () => ({
			branch: "main",
			items: Object.keys(files)
				.filter((f) => files[f] !== base[f])
				.map((path) => ({
					path,
					kind: path in base ? "edited" : "new",
					added: 1,
					removed: path in base ? 1 : 0,
				})),
		}),
		change_base: ({ path }) => base[path] ?? "",
		thread_asked: () =>
			Object.values(messages)
				.flat()
				.filter(([role]) => role === "user")
				.map(([, body]) => body)
				.reverse(),
		thread_messages: ({ thread }) =>
			(messages[thread] ?? []).map(([role, body, path = null], i) => ({
				seq: i + 1,
				role,
				body,
				path,
			})),
		thread_delete: () => null,
		thread_settle: () => null,
		models_list: () =>
			[
				["opus", "Opus 5.6"],
				["sonnet", "Sonnet 5.6"],
				["fable", "Fable 5.2"],
				["haiku", "Haiku 5.5"],
				["claude-opus-5-5", "Opus 5.5", true],
				["claude-sonnet-5-5", "Sonnet 5.5", true],
			].map(([id, name, more = false], i) => ({
				id,
				name,
				more,
				isDefault: i === 0,
				efforts: ["low", "medium", "high", "xhigh", "max"],
				defaultEffort: null,
			})),
		workspace_action: ({ epoch, action, progress }) => {
			if (epoch !== view.epoch) throw "stale";
			if (window.qa.workspaceAction) {
				const send =
					progress &&
					callbacks.get(
						progress.id ?? Number(String(progress).split(":").pop()),
					);
				let index = 0;
				return window.qa.workspaceAction(
					action,
					send && ((message) => send({ index: index++, message })),
				);
			}
			if (action.kind === "catalog")
				return { catalog: { plan: "core", features: [] }, providers: [] };
			throw "Acción de prueba no configurada.";
		},
		usage_tokens: () => {
			const now = Math.floor(Date.now() / 900_000) * 900;
			const rows = [];
			for (let d = 210; d >= 0; d--)
				[
					["claude-code", "claude-opus-5-6", 9e7, 1],
					["claude-code", "claude-sonnet-5-6", 2e7, 3],
					["codex", "gpt-6.3-astra", 7e7, 2],
					["antigravity", "gemini-4-neon", 4e6, 5],
					["opencode", "kimi-k3", 4e5, 9],
					["devin", "swe-2-high", 1e5, 11],
				].forEach(([provider, model, size, every], i) => {
					if (d % every || (d + i) % 7 === 5 || (d > 60 && d < 82)) return;
					const n = Math.round(size * (0.3 + ((d * 37 + i * 11) % 50) / 40));
					rows.push({
						provider,
						model,
						at: now - d * 86400,
						input: Math.round(n * 0.01),
						read: Math.round(n * 0.96),
						write: Math.round(n * 0.02),
						output: Math.round(n * 0.01),
						calls: 40 + (d % 30),
					});
				});
			return rows;
		},
		spotify_transport: ({ action }) => {
			const track = window.qa.track;
			if (!track) return null;
			if (action === "toggle") track.playing = !track.playing;
			return { ...track };
		},
		usage_quota: ({ provider }) => {
			const now = Math.floor(Date.now() / 1000);
			const limit = (name, minutes, used, hours) => ({
				name,
				minutes,
				used,
				resetsAt: now + hours * 3600,
			});
			return {
				"claude-code": {
					plan: "pro",
					resets: null,
					limits: [
						limit("Últimas 5 horas", 300, 35, 3.9),
						limit("Semanal", 10080, 32, 109),
					],
				},
				codex: {
					plan: "plus",
					resets: 1,
					limits: [
						limit("Últimas 5 horas", 300, 100, 2.4),
						limit("Semanal", 10080, 16, 165),
					],
				},
				antigravity: {
					plan: null,
					resets: null,
					limits: [limit("Semanal · Gemini", 10080, 92, 40)],
				},
			}[provider];
		},
		turn_start: ({ thread, task }) => {
			const { prompt } = task;
			window.qa.sent = { thread, ...task };
			const id = thread ?? (task.fork ? "f1" : "t9");
			messages[id] = [...(messages[id] ?? []), ["user", prompt]];
			return id;
		},
		turn_stop: () => null,
		permission_pending: () => [],
		permission_answer: ({ thread, id }) =>
			window.qa.emit({ type: "permissionEnd", thread, id }),
		history_list: () => window.qa.history ?? [],
		history_restore: ({ paths }) => {
			for (const p of paths) {
				if (p in base) files[p] = base[p];
				else delete files[p];
			}
			window.qa.history[0].files.forEach((f) => {
				if (paths.includes(f.path)) f.status = "restored";
			});
		},
		history_preview: ({ path }) => ({
			before: base[path] ?? null,
			after: files[path],
			originalAfter: files[path],
			revision: "r1",
			lines: [],
		}),
		history_restore_lines: () => null,
		replay_list: () => ({
			cut: false,
			steps: [{ seq: 5, path: "src/refund.ts" }],
		}),
		replay_frame: () => ({
			before: base["src/refund.ts"],
			after: base["src/refund.ts"].replace(
				"l.price, 0",
				"l.price * l.quantity, 0",
			),
		}),
		replay_rewind: ({ count }) => {
			files["src/refund.ts"] = count
				? base["src/refund.ts"].replace("l.price, 0", "l.price * l.quantity, 0")
				: base["src/refund.ts"];
			return ["src/refund.ts"];
		},
		usage_spent: () =>
			[
				["w1", "tienda", "t1", "Corregir el total", "claude-code", 1, 1240000],
				["w1", "tienda", "t2", "Agregar prueba", "codex", 2, null],
				[
					"w2",
					"Barra Norte",
					"o1",
					"Ordenar catálogo",
					"claude-code",
					3,
					310000,
				],
				["w3", "viejo", "o9", "De hace meses", "claude-code", 70, 9000000],
			].map(([workspace, project, thread, title, provider, days, cost]) => ({
				workspace,
				project,
				thread,
				title,
				provider,
				at: Date.now() - days * 86_400_000,
				input: 12000,
				output: 800,
				cost,
			})),
	};
	window.__TAURI_INTERNALS__ = {
		transformCallback(fn) {
			callbacks.set(next, fn);
			return next++;
		},
		unregisterCallback: (id) => callbacks.delete(id),
		async invoke(name, args = {}) {
			calls.push([name, args]);
			if (!handlers[name]) throw `unknown ${name}`;
			return (await handlers[name](args)) ?? null;
		},
	};
	window.qa = {
		messages,
		files,
		calls,
		emit: (event) =>
			sink({ index: index++, message: { epoch: view.epoch, ...event } }),
		disk(path, text) {
			files[path] = text;
			window.qa.emit({ type: "files", paths: [path] });
		},
	};
}
