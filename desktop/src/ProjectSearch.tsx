import { CaseSensitive, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { FileIcon } from "./FileIcon";
import { tr, trx } from "./i18n";
import { type Hit, ipc, type Results } from "./ipc";
import { get, navigate, useStore } from "./store";
import "./styles/search.css";

let request = 0;
export default function ProjectSearch() {
	const lookup = useStore((s) => s.lookup);
	const input = useRef<HTMLInputElement>(null);
	const [query, setQuery] = useState(lookup.query);
	const [exact, setExact] = useState(false);
	const [definition, define] = useState(lookup.definition);
	const [results, show] = useState<Results | null>(null);
	const [error, fail] = useState("");
	const [cancelled, cancel] = useState(false);
	const tick = useStore((s) => s.tree);
	useEffect(() => {
		setQuery(lookup.query);
		define(lookup.definition);
		cancel(false);
		input.current?.focus();
		input.current?.select();
	}, [lookup]);
	useEffect(() => {
		const epoch = get().view?.epoch;
		show(null);
		fail("");
		if (!epoch || !query.trim() || cancelled) return;
		let alive = true,
			running = false;
		const id = ++request;
		const timer = setTimeout(
			() => {
				running = true;
				void ipc
					.search(epoch, id, query, definition, definition || exact)
					.then((data) => {
						if (!alive || get().view?.epoch !== epoch) return;
						show(data);
						if (
							definition &&
							data.hits.length === 1 &&
							document.activeElement === input.current
						)
							void navigate(data.hits[0]);
					})
					.catch((e) => {
						if (alive) fail(String(e));
					})
					.finally(() => {
						running = false;
					});
			},
			definition ? 0 : 180,
		);
		return () => {
			alive = false;
			clearTimeout(timer);
			if (running) void ipc.cancelSearch(epoch, id).catch(() => {});
		};
	}, [query, definition, exact, cancelled, tick]);
	const groups = new Map<string, Hit[]>();
	for (const hit of results?.hits ?? []) {
		const list = groups.get(hit.path) ?? [];
		list.push(hit);
		groups.set(hit.path, list);
	}
	const busy = !!query && !results && !error && !cancelled;
	return (
		<section
			className="project-search"
			aria-label={tr("Resultados del proyecto")}
		>
			<div className="search-row">
				<Search />
				<input
					aria-label={tr("Buscar en archivos")}
					ref={input}
					placeholder={tr("Buscar texto")}
					value={query}
					maxLength={512}
					onChange={(e) => {
						setQuery(e.target.value);
						define(false);
						cancel(false);
					}}
					onKeyDown={(e) => {
						if (e.key === "Escape") {
							if (busy) cancel(true);
							else {
								setQuery("");
								define(false);
							}
						}
						if (e.key === "Enter") {
							if (cancelled) cancel(false);
							else if (results?.hits[0]) void navigate(results.hits[0]);
						}
					}}
				/>
				<button
					type="button"
					className="icon"
					aria-label={tr("Distinguir mayúsculas")}
					title={tr("Distinguir mayúsculas")}
					disabled={definition}
					aria-pressed={definition || exact}
					onClick={() => setExact(!exact)}
				>
					<CaseSensitive />
				</button>
				{query && (
					<button
						type="button"
						className="icon"
						aria-label={busy ? tr("Cancelar búsqueda") : tr("Limpiar búsqueda")}
						onClick={() => {
							if (busy) cancel(true);
							else {
								setQuery("");
								define(false);
							}
							input.current?.focus();
						}}
					>
						<X />
					</button>
				)}
			</div>
			{definition && <small>{tr("Declaraciones por nombre · sin LSP")}</small>}
			<small role="status">
				{error ||
					(!query.trim()
						? tr("Buscá en los archivos del proyecto.")
						: cancelled
							? tr("Cancelada · Enter para repetir")
							: !results
								? tr("Buscando…")
								: !results.hits.length
									? tr("Sin coincidencias")
									: trx`${results.hits.length}${results.truncated ? "+" : ""} en ${groups.size} ${groups.size === 1 ? tr("archivo") : tr("archivos")}`)}
			</small>
			<div className="search-results">
				{[...groups].map(([path, hits]) => (
					<details open key={path}>
						<summary title={path}>
							<FileIcon name={path} />
							<span className="clip">{path.split("/").pop()}</span>
							<small className="clip">
								{path.split("/").slice(0, -1).join("/")}
							</small>
						</summary>
						{hits.map((h) => (
							<button
								type="button"
								key={`${h.line}:${h.column}`}
								title={h.text}
								onClick={() => void navigate(h)}
							>
								<small>{h.line}</small>
								<code className="clip">
									{h.column > 7 ? "…" : ""}
									{h.text
										.slice(Math.max(0, h.column - 7), h.column - 1)
										.trimStart()}
									<mark>
										{h.text.slice(h.column - 1, h.column - 1 + h.length) ||
											query}
									</mark>
									{h.text.slice(h.column - 1 + h.length)}
								</code>
							</button>
						))}
					</details>
				))}
			</div>
		</section>
	);
}
