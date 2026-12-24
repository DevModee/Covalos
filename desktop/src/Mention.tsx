import { type RefObject, useEffect, useRef, useState } from "react";
import { FileIcon } from "./FileIcon";
import { tr } from "./i18n";
import type { Matches } from "./search.worker";
import { searchFiles, useStore } from "./store";

const TYPED = /(^|\s)@([^\s@"]*)$/;
const SHOWN = 7;

/** Files of the project by name, while writing «@…». Answers the keys the text box passes on. */
export function useMention(
	box: RefObject<HTMLTextAreaElement | null>,
	text: string,
	setText: (text: string) => void,
) {
	const [query, setQuery] = useState<string | null>(null);
	const [found, setFound] = useState<string[]>([]);
	const [at, setAt] = useState(0);
	const worker = useRef<Worker | null>(null);
	const id = useRef(0);
	/** The last answer, which may not be drawn yet. */
	const latest = useRef<{ id: number; found: string[] }>({ id: 0, found: [] });
	const hurried = useRef(false);
	const take = useRef((_: string) => {});
	const tree = useStore((s) => s.tree);
	const epoch = useStore((s) => s.view?.epoch);
	const loaded = useRef("");
	const open = query !== null;
	useEffect(() => {
		if (!open) return;
		const key = `${epoch}:${tree}`;
		if (loaded.current === key) return;
		loaded.current = key;
		worker.current?.terminate();
		const w = new Worker(new URL("./search.worker.ts", import.meta.url), {
			type: "module",
		});
		worker.current = w;
		w.onmessage = (e: MessageEvent<Matches>) => {
			if (e.data.id !== id.current) return;
			const list = e.data.found.slice(0, SHOWN);
			latest.current = { id: e.data.id, found: list };
			setFound(list);
			setAt(0);
			if (hurried.current && e.data.found[0]) take.current(e.data.found[0]);
			hurried.current = false;
		};
		void searchFiles()
			.then((paths) => {
				if (paths && worker.current === w)
					w.postMessage({ paths, id: id.current, query: asked.current });
			})
			.catch(() => {
				// The next «@» tries again.
				if (worker.current === w) loaded.current = "";
			});
	}, [open, epoch, tree]);
	const asked = useRef("");
	useEffect(() => () => worker.current?.terminate(), []);
	/** After each key or click: is the cursor at the end of a mention? */
	const look = () => {
		const el = box.current;
		const typed =
			el && el.selectionStart === el.selectionEnd
				? el.value.slice(0, el.selectionStart).match(TYPED)
				: null;
		const next = typed ? typed[2] : null;
		if (next === query) return;
		setQuery(next);
		if (next === null) return setFound([]);
		asked.current = next;
		hurried.current = false;
		worker.current?.postMessage({ id: ++id.current, query: next });
	};
	const close = () => {
		hurried.current = false;
		setQuery(null);
		setFound([]);
	};
	const choose = (path: string) => {
		const el = box.current;
		if (!el) return;
		const head = el.value.slice(0, el.selectionStart);
		const start = head.length - (query?.length ?? 0);
		const name = /\s/.test(path) ? `"${path}"` : path;
		const tail = text.slice(el.selectionStart);
		const gap = tail.startsWith(" ") ? "" : " ";
		setText(`${head.slice(0, start)}${name}${gap}${tail}`);
		close();
		const cursor = start + name.length + 1;
		requestAnimationFrame(() => {
			el.focus();
			el.setSelectionRange(cursor, cursor);
		});
	};
	take.current = choose;
	/** True when the key was for the list. */
	const key = (name: string) => {
		if (!open) return false;
		if (name === "Escape") close();
		else if (!found.length) return false;
		else if (name === "ArrowDown") setAt((at + 1) % found.length);
		else if (name === "ArrowUp") setAt((at + found.length - 1) % found.length);
		else if (name === "Enter" || name === "Tab") {
			// The list still answers the previous letter: the right one is on its way.
			const now = latest.current;
			if (now.id !== id.current) hurried.current = true;
			else {
				const path = now.found === found ? found[at] : now.found[0];
				if (path) choose(path);
			}
		} else return false;
		return true;
	};
	const start = () => {
		const el = box.current;
		if (!el) return;
		const cut = el.selectionStart;
		const before = text.slice(0, cut);
		const gap = !before || /\s$/.test(before) ? "" : " ";
		setText(`${before}${gap}@${text.slice(cut)}`);
		const cursor = cut + gap.length + 1;
		requestAnimationFrame(() => {
			el.focus();
			el.setSelectionRange(cursor, cursor);
			look();
		});
	};
	const list =
		open && found.length > 0 ? (
			<div
				className="mention"
				id="mention"
				role="listbox"
				aria-label={tr("Archivos del proyecto")}
			>
				{found.map((path, i) => {
					const cut = path.lastIndexOf("/") + 1;
					return (
						<div
							key={path}
							id={`mention-${i}`}
							role="option"
							tabIndex={-1}
							aria-selected={i === at}
							title={path}
							onMouseMove={() => i !== at && setAt(i)}
							onMouseDown={(e) => {
								e.preventDefault();
								choose(path);
							}}
						>
							<FileIcon name={path.slice(cut)} />
							<span>{path.slice(cut)}</span>
							<small className="clip">
								{path.slice(0, Math.max(0, cut - 1))}
							</small>
						</div>
					);
				})}
			</div>
		) : null;
	return {
		list,
		look,
		key,
		close,
		start,
		current: list ? `mention-${at}` : undefined,
	};
}
