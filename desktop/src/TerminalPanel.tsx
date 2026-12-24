import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { ChevronDown, Eraser, MessageSquare, RotateCcw, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { printed } from "./checks";
import { tr } from "./i18n";
import { ipc } from "./ipc";
import { actionOf } from "./keys";
import { current } from "./prefs";
import { ask, get, say, toggleTerminal, typedCommand, useStore } from "./store";
import { signals } from "./workspace/signals";
import "@xterm/xterm/css/xterm.css";
import "./styles/terminal.css";

let serial = 0;
/** The last lines that were printed, joined where the width broke them. */
function tail(term: Terminal, rows: number) {
	const buffer = term.buffer.active;
	const lines: string[] = [];
	for (let i = Math.max(0, buffer.length - rows); i < buffer.length; i++) {
		const row = buffer.getLine(i);
		const text = row?.translateToString(true) ?? "";
		if (row?.isWrapped && lines.length) lines[lines.length - 1] += text;
		else lines.push(text);
	}
	return lines.join("\n").trim();
}
/** What is selected, or the last lines that were printed. */
const output = (term: Terminal) =>
	term.getSelection().trim() ||
	tail(term, 400).split("\n").slice(-40).join("\n").slice(-6000);
function colors() {
	const css = getComputedStyle(document.documentElement);
	const color = (name: string) => css.getPropertyValue(`--${name}`).trim();
	return {
		background: color("surface"),
		foreground: color("text"),
		cursor: color("accent"),
		selectionBackground: `${color("focus")}55`,
		red: color("error"),
		green: color("success"),
		yellow: color("warning"),
		blue: color("link"),
		cyan: color("code-type"),
		magenta: color("code-keyword"),
	};
}
export default function TerminalPanel({
	epoch,
	visible,
	full,
}: {
	epoch: number;
	visible: boolean;
	full: boolean;
}) {
	const host = useRef<HTMLDivElement>(null);
	const api = useRef<Terminal | null>(null);
	const refit = useRef(() => {});
	const [state, status] = useState(tr("Abriendo…"));
	const [session, restart] = useState(0);
	const [height, resize] = useState(214);
	const prefs = useStore((s) => s.prefs);
	useEffect(() => {
		const el = host.current;
		if (!el) return;
		const id = ++serial;
		const term = new Terminal({
			theme: colors(),
			fontFamily: '"JetBrains Mono", Consolas, monospace',
			fontSize: current().termSize,
			lineHeight: 1.27,
			scrollback: Number(current().termScroll),
			allowProposedApi: false,
			allowTransparency: false,
			screenReaderMode: false,
			cursorStyle: current().termCursor,
			cursorBlink: current().termBlink,
			minimumContrastRatio: 4.5,
		});
		const fit = new FitAddon();
		term.loadAddon(fit);
		term.open(el);
		api.current = term;
		const read = () => tail(term, 1500);
		printed.read = read;
		let live = true,
			online = false,
			exited = false,
			frame = 0;
		const mine = () => live && get().view?.epoch === epoch;
		const onError = (error: unknown) => {
			if (mine() && !exited) say(error);
		};
		const adapt = () => {
			if (!mine() || !el.clientWidth || !el.clientHeight) return;
			fit.fit();
		};
		refit.current = adapt;
		term.onSelectionChange(() => {
			const text = current().termCopy && term.getSelection();
			if (text) void navigator.clipboard.writeText(text).catch(() => {});
		});
		adapt();
		const observer = new ResizeObserver(() => {
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(adapt);
		});
		observer.observe(el);
		term.onResize(({ cols, rows }) => {
			if (online) void ipc.sizeTerminal(epoch, id, cols, rows).catch(onError);
		});
		term.attachCustomKeyEventHandler(
			(e) =>
				actionOf(e) !== "terminal" &&
				actionOf(e) !== "mode" &&
				!(e.ctrlKey && e.key.toLowerCase() === "c" && term.hasSelection()),
		);
		// Queue early ConPTY cursor reports until the open command has resolved.
		let connected = () => {};
		let writing = new Promise<void>((resolve) => {
			connected = resolve;
		});
		term.onData((data) => {
			if (exited) return;
			if (/[\r\n]/.test(data)) signals.clearTerminal(epoch);
			for (let at = 0; at < data.length; ) {
				let end = Math.min(data.length, at + 8192);
				if (end < data.length && /[\uD800-\uDBFF]/.test(data[end - 1])) end--;
				const part = data.slice(at, end);
				writing = writing
					.then(() =>
						mine() && online ? ipc.writeTerminal(epoch, id, part) : undefined,
					)
					.catch(onError);
				at = end;
			}
		});
		status(tr("Abriendo…"));
		void ipc
			.openTerminal(epoch, id, term.cols, term.rows, ({ data, exit }) => {
				if (!mine()) return;
				if (data) {
					signals.terminal(epoch, data);
					term.write(data);
				}
				if (exit) {
					exited = true;
					online = false;
					status(tr("Proceso finalizado"));
				}
			})
			.then(() => {
				if (!mine()) return ipc.closeTerminal(epoch, id).catch(() => {});
				if (exited) return;
				online = true;
				status("");
				adapt();
				if (el.clientWidth && get().terminal === "open") term.focus();
			})
			.catch((error) => {
				if (mine()) {
					exited = true;
					status(tr("No se pudo abrir"));
					say(error);
				}
			})
			.finally(connected);
		return () => {
			live = online = false;
			observer.disconnect();
			cancelAnimationFrame(frame);
			api.current = null;
			if (printed.read === read) printed.read = null;
			signals.clearTerminal(epoch);
			term.dispose();
			void ipc.closeTerminal(epoch, id).catch(() => {});
		};
	}, [epoch, session]);
	useEffect(() => {
		if (api.current) {
			const { options } = api.current;
			options.theme = colors();
			options.fontSize = prefs.termSize;
			options.cursorStyle = prefs.termCursor;
			options.cursorBlink = prefs.termBlink && prefs.motion !== "off";
			options.scrollback = Number(prefs.termScroll);
			refit.current();
		}
	}, [prefs]);
	useEffect(() => {
		if (visible) api.current?.focus();
	}, [visible]);
	const command = useStore((s) => s.command);
	useEffect(() => {
		if (!command || state || !api.current) return;
		// PowerShell needs its prompt on screen before the first key.
		const timer = setTimeout(
			() => {
				api.current?.input(command.text + (command.run ? "\r" : ""));
				typedCommand();
			},
			command.run ? 700 : 0,
		);
		return () => clearTimeout(timer);
	}, [command, state]);
	// The panel of Luma floats above the terminal, never over its controls.
	useEffect(() => {
		const root = document.documentElement.style;
		root.setProperty("--console", visible && !full ? `${height}px` : "0px");
		return () => void root.removeProperty("--console");
	}, [visible, full, height]);
	const adjust = (value: number) =>
		resize(Math.max(125, Math.min(window.innerHeight - 170, value)));
	return (
		<section
			aria-label={tr("Terminal integrada")}
			hidden={!visible}
			className="console"
			data-full={full}
			style={{ height }}
		>
			{!full && (
				<button
					type="button"
					className="resize-console"
					aria-label={tr("Altura de terminal")}
					title={tr("Arrastrá para ajustar la altura")}
					onPointerDown={(e) => {
						e.preventDefault();
						e.currentTarget.setPointerCapture(e.pointerId);
					}}
					onPointerMove={(e) => {
						if (e.currentTarget.hasPointerCapture(e.pointerId))
							adjust(
								(e.currentTarget.parentElement?.getBoundingClientRect()
									.bottom ?? 0) - e.clientY,
							);
					}}
					onKeyDown={(e) => {
						if (e.key === "ArrowUp" || e.key === "ArrowDown") {
							e.preventDefault();
							adjust(height + (e.key === "ArrowUp" ? 18 : -18));
						}
					}}
				/>
			)}
			<div className="console-bar">
				<strong>Terminal</strong>
				<small role="status">{state}</small>
				<button
					type="button"
					className="icon"
					aria-label={tr("Llevar la salida a Luma")}
					title={tr("Llevar a Luma lo seleccionado, o las últimas líneas")}
					onClick={() => {
						const text = api.current && output(api.current);
						if (text)
							ask({ label: tr("Salida de la terminal"), lang: "", text });
						else say(tr("La terminal todavía no mostró nada."));
					}}
				>
					<MessageSquare />
				</button>
				<button
					type="button"
					className="icon"
					aria-label={tr("Limpiar terminal")}
					title={tr("Limpiar pantalla")}
					onClick={() => {
						api.current?.clear();
						api.current?.focus();
					}}
				>
					<Eraser />
				</button>
				{state && state !== tr("Abriendo…") && (
					<button
						type="button"
						className="icon"
						aria-label={tr("Reabrir terminal")}
						onClick={() => restart(session + 1)}
					>
						<RotateCcw />
					</button>
				)}
				<button
					type="button"
					className="icon"
					aria-label={tr("Ocultar terminal")}
					title={tr("Ocultar y mantener el proceso")}
					onClick={() => toggleTerminal()}
				>
					<ChevronDown />
				</button>
				<button
					type="button"
					className="icon"
					aria-label={tr("Cerrar terminal")}
					title={tr("Cerrar terminal y terminar el proceso")}
					onClick={() => toggleTerminal(true)}
				>
					<X />
				</button>
			</div>
			<div className="terminal-host" ref={host} />
		</section>
	);
}
