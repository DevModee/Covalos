// Runs inside the page shown in the browser of Covalos, and only there. It points at elements
// and describes them. It has no native capability: it only answers the window that shows it.
(() => {
	if (window === window.top || window.parent !== window.top) return;
	const HOSTS = ["http://tauri.localhost", "tauri://localhost"];
	const KEPT = ["color", "backgroundColor", "fontSize", "fontWeight", "padding", "margin", "borderRadius", "gap", "display"];
	let app = null;
	const tell = (type, data = {}) => app && window.parent.postMessage({ covalos: type, ...data }, app);
	const clip = (text, n) => (text ?? "").replace(/\s+/g, " ").trim().slice(0, n);

	function selectorOf(el) {
		if (el.id && document.querySelectorAll(`#${CSS.escape(el.id)}`).length === 1) return `#${CSS.escape(el.id)}`;
		const parts = [];
		for (let at = el; at && at !== document.documentElement; at = at.parentElement) {
			const tag = at.localName;
			const same = at.parentElement ? [...at.parentElement.children].filter((c) => c.localName === tag) : [];
			parts.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(at) + 1})` : tag);
			if (at.id) {
				parts[0] = `#${CSS.escape(at.id)}`;
				break;
			}
		}
		return parts.join(" > ");
	}
	/** Where the framework says it was written. Only development builds say it. */
	function sourceOf(el) {
		try {
			for (let at = el; at; at = at.parentElement) {
				const astro = at.getAttribute("data-astro-source-file");
				if (astro) return { file: astro, line: Number.parseInt(at.getAttribute("data-astro-source-loc"), 10) || null, component: null };
				const svelte = at.__svelte_meta?.loc;
				if (svelte?.file) return { file: svelte.file, line: svelte.line ?? null, component: null };
				const vue = at.__vueParentComponent?.type;
				if (vue?.__file) return { file: vue.__file, line: null, component: vue.__name ?? vue.name ?? null };
				const key = Object.keys(at).find((k) => k.startsWith("__reactFiber$"));
				if (!key) continue;
				let name = null;
				for (let fiber = at[key]; fiber; fiber = fiber.return) {
					if (!name && typeof fiber.type === "function") name = fiber.type.displayName || fiber.type.name || null;
					if (fiber._debugSource?.fileName)
						return { file: fiber._debugSource.fileName, line: fiber._debugSource.lineNumber ?? null, component: name };
					const own = String(fiber._debugStack?.stack ?? "")
						.split("\n")
						.map((row) => row.match(/(https?:\/\/[^\s)]+?):\d+:\d+\)?$/)?.[1])
						.find((url) => url && !/node_modules|\/@|react[-.]|\.vite\//.test(url));
					if (own) {
						for (let up = fiber; up && !name; up = up.return)
							if (typeof up.type === "function") name = up.type.displayName || up.type.name || null;
						return { file: own, line: null, component: name };
					}
				}
				return { file: null, line: null, component: name };
			}
		} catch {
			// The internals of a framework may change. The page works all the same.
		}
		return null;
	}
	function describe(el) {
		const box = el.getBoundingClientRect();
		const css = getComputedStyle(el);
		return {
			selector: selectorOf(el),
			tag: el.localName,
			id: clip(el.id, 120),
			classes: clip(el.getAttribute("class"), 300),
			test: clip(el.getAttribute("data-testid"), 120),
			text: clip(el.innerText ?? el.textContent, 200),
			html: (el.outerHTML ?? "").slice(0, 1200),
			width: Math.round(box.width),
			height: Math.round(box.height),
			styles: Object.fromEntries(KEPT.map((k) => [k, css[k]])),
			source: sourceOf(el),
		};
	}

	let host = null;
	let frame = null;
	let label = null;
	let over = null;
	function draw() {
		if (!host || !over) return;
		const r = over.getBoundingClientRect();
		Object.assign(frame.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` });
		const cls = typeof over.className === "string" ? over.className.trim().split(/\s+/)[0] : "";
		label.textContent = `${over.localName}${over.id ? `#${over.id}` : cls ? `.${cls}` : ""}  ${Math.round(r.width)} × ${Math.round(r.height)}`;
		label.style.left = `${Math.max(4, Math.min(innerWidth - label.offsetWidth - 4, r.left))}px`;
		label.style.top = `${r.top > 30 ? r.top - 26 : Math.min(innerHeight - 26, r.bottom + 5)}px`;
	}
	const move = (e) => {
		const el = document.elementFromPoint(e.clientX, e.clientY);
		if (!el || el === host) return;
		over = el;
		draw();
	};
	const hold = (e) => {
		e.preventDefault();
		e.stopImmediatePropagation();
	};
	const pick = (e) => {
		hold(e);
		if (!e.isTrusted) return;
		const el = over ?? document.elementFromPoint(e.clientX, e.clientY);
		stop();
		if (el) tell("picked", { info: describe(el) });
	};
	const keys = (e) => {
		if (e.key !== "Escape") return;
		hold(e);
		stop();
		tell("cancel");
	};
	const quiet = ["pointerdown", "pointerup", "mousedown", "mouseup", "dblclick", "contextmenu"];
	function start() {
		if (host) return;
		host = document.createElement("div");
		host.style.cssText = "all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none";
		const root = host.attachShadow({ mode: "closed" });
		frame = document.createElement("i");
		frame.style.cssText = "position:fixed;box-sizing:border-box;border:2px solid #d5f784;border-radius:4px;background:#d5f78422;box-shadow:0 0 0 1px #0b0d0b99";
		label = document.createElement("b");
		label.style.cssText = "position:fixed;padding:3px 7px;font:600 11px/15px system-ui;color:#0b0d0b;background:#d5f784;border-radius:5px;white-space:nowrap";
		root.append(frame, label);
		document.documentElement.append(host);
		document.documentElement.style.setProperty("cursor", "crosshair", "important");
		addEventListener("pointermove", move, true);
		addEventListener("click", pick, true);
		addEventListener("keydown", keys, true);
		addEventListener("scroll", draw, true);
		for (const type of quiet) addEventListener(type, hold, true);
	}
	function stop() {
		host?.remove();
		host = over = null;
		document.documentElement.style.removeProperty("cursor");
		removeEventListener("pointermove", move, true);
		removeEventListener("click", pick, true);
		removeEventListener("keydown", keys, true);
		removeEventListener("scroll", draw, true);
		for (const type of quiet) removeEventListener(type, hold, true);
	}

	const failures = [];
	const fail = (text) => {
		const line = clip(String(text), 400);
		if (!line || failures.length >= 30 || failures.includes(line)) return;
		failures.push(line);
		tell("failure", { text: line });
	};
	addEventListener("error", (e) => {
		if (e.message) fail(`${e.message}${e.filename ? ` (${e.filename}:${e.lineno}:${e.colno})` : ""}`);
	});
	addEventListener("unhandledrejection", (e) => fail(`Promesa sin atender: ${e.reason?.message ?? e.reason}`));
	const hello = () => tell("ready", { url: location.href, title: clip(document.title, 120), failures });
	addEventListener("message", (e) => {
		if (e.source !== window.parent || !HOSTS.includes(e.origin) || !e.data?.covalos) return;
		app = e.origin;
		const { covalos: type, selector } = e.data;
		if (type === "hello") hello();
		else if (type === "pick") start();
		else if (type === "stop") stop();
		else if (type === "back") history.back();
		else if (type === "look") {
			let el = null;
			try {
				el = document.querySelector(String(selector));
			} catch {
				// A selector that stopped being valid finds nothing.
			}
			tell("looked", { info: el && describe(el) });
		}
	});
	// Pages that change of address without loading again.
	let known = "";
	setInterval(() => {
		if (!app || location.href === known) return;
		known = location.href;
		hello();
	}, 600);
})();
