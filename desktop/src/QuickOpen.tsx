import { Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { tr } from "./i18n";
import type { Matches } from "./search.worker";
import { openFile, searchFiles } from "./store";

export function QuickOpen({ onClose }: { onClose: () => void }) {
	const dialog = useRef<HTMLDialogElement>(null);
	const input = useRef<HTMLInputElement>(null);
	const worker = useRef<Worker | null>(null);
	const request = useRef({ id: 0, query: "" });
	const [result, setResult] = useState<Matches | null>(null);
	const [failed, setFailed] = useState(false);
	const found = result?.found;
	const [at, setAt] = useState(0);
	const hurried = useRef(false);
	/** The last answer, which may not be drawn yet. */
	const latest = useRef<Matches | null>(null);
	const load = useCallback(() => {
		worker.current?.terminate();
		setFailed(false);
		setResult(null);
		input.current?.focus();
		const w = new Worker(new URL("./search.worker.ts", import.meta.url), {
			type: "module",
		});
		worker.current = w;
		const fail = () => {
			if (worker.current !== w) return;
			w.terminate();
			worker.current = null;
			setFailed(true);
			setResult(null);
		};
		w.onerror = fail;
		w.onmessage = (e: MessageEvent<Matches>) => {
			if (worker.current !== w || e.data.id !== request.current.id) return;
			setResult(e.data);
			latest.current = e.data;
			setAt(0);
			if (hurried.current && e.data.found[0]) {
				dialog.current?.close();
				void openFile(e.data.found[0]);
			}
			hurried.current = false;
		};
		searchFiles()
			.then((paths) => {
				if (worker.current !== w) return;
				if (!paths) return dialog.current?.close();
				// The user may have typed while the project index was loading.
				w.postMessage({ paths, ...request.current });
			})
			.catch(fail);
	}, []);
	useEffect(() => {
		dialog.current?.showModal();
		load();
		return () => {
			worker.current?.terminate();
			worker.current = null;
		};
	}, [load]);
	const open = (path: string) => {
		dialog.current?.close();
		void openFile(path);
	};
	const choose = (path: string | undefined) => {
		// Enter came before the answer to the last letter: it opens as soon as it arrives.
		const now = latest.current;
		if (now?.id !== request.current.id) {
			hurried.current = true;
			return;
		}
		const right = now === result ? path : now.found[0];
		if (!right) return;
		open(right);
	};
	return (
		<dialog
			ref={dialog}
			className="quick"
			aria-label={tr("Buscar archivo")}
			onClose={onClose}
			onClick={(e) => {
				if (e.target === dialog.current) dialog.current.close();
			}}
			onKeyDown={(e) => {
				if (e.target !== input.current || e.nativeEvent.isComposing) return;
				const n = found?.length ?? 0;
				if (e.key === "Enter") choose(found?.[at]);
				else if (n && e.key === "ArrowDown") setAt((at + 1) % n);
				else if (n && e.key === "ArrowUp") setAt((at + n - 1) % n);
				else return;
				e.preventDefault();
			}}
		>
			<label className="find">
				<Search />
				<input
					ref={input}
					autoFocus
					role="combobox"
					aria-expanded="true"
					aria-controls="found"
					aria-activedescendant={found?.length ? `f${at}` : undefined}
					aria-label={tr("Nombre del archivo")}
					placeholder={tr("Nombre del archivo")}
					onChange={(e) => {
						hurried.current = false;
						request.current = {
							id: request.current.id + 1,
							query: e.target.value,
						};
						worker.current?.postMessage(request.current);
					}}
				/>
			</label>
			<div
				id="found"
				role="listbox"
				aria-label={tr("Archivos")}
				hidden={!found?.length}
			>
				{found?.map((path, i) => {
					const cut = path.lastIndexOf("/") + 1;
					return (
						<div
							key={path}
							id={`f${i}`}
							role="option"
							tabIndex={-1}
							aria-selected={i === at}
							title={path}
							ref={
								i === at
									? (el) => el?.scrollIntoView({ block: "nearest" })
									: undefined
							}
							onPointerMove={() => i !== at && setAt(i)}
							onClick={() => open(path)}
							onKeyDown={() => {}}
						>
							<strong className="clip" style={{ maxWidth: "100%" }}>
								{path.slice(cut)}
							</strong>
							<small className="clip">{path.slice(0, cut)}</small>
						</div>
					);
				})}
			</div>
			{failed ? (
				<div className="model-note" role="alert">
					{tr("No se pudo cargar la lista de archivos.")}
					<button className="button" type="button" onClick={load}>
						{tr("Reintentar")}
					</button>
				</div>
			) : (
				!found?.length && (
					<p className="meta model-note" role="status">
						{found
							? tr("Ningún archivo coincide.")
							: tr("Buscando archivos del proyecto…")}
					</p>
				)
			)}
		</dialog>
	);
}
