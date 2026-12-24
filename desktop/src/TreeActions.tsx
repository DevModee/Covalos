import {
	Ellipsis,
	FilePlus2,
	FolderInput,
	FolderPlus,
	Trash2,
	X,
} from "lucide-react";
import {
	createContext,
	type ReactNode,
	useContext,
	useRef,
	useState,
} from "react";
import { tr, trx } from "./i18n";
import type { Entry, TreeAction } from "./ipc";
import { changeTree } from "./store";

type Kind = TreeAction["kind"];
const labels = {
	file: tr("Nuevo archivo"),
	folder: tr("Nueva carpeta"),
	move: tr("Renombrar o mover"),
	trash: tr("Mover a la papelera"),
};
const Show = createContext<(btn: HTMLElement, entry?: Entry) => void>(() => {});
export function TreeActions({ entry }: { entry?: Entry }) {
	const show = useContext(Show);
	return (
		<button
			type="button"
			className="tree-more icon"
			aria-label={
				entry ? trx`Acciones de ${entry.name}` : tr("Nuevo archivo o carpeta")
			}
			title={entry ? tr("Más acciones") : tr("Nuevo archivo o carpeta")}
			onClick={(e) => show(e.currentTarget, entry)}
		>
			{entry ? <Ellipsis /> : <FilePlus2 />}
		</button>
	);
}
export function TreeProvider({ children }: { children: ReactNode }) {
	const [entry, setEntry] = useState<Entry>();
	const menu = useRef<HTMLDivElement>(null),
		dialog = useRef<HTMLDialogElement>(null);
	const [kind, setKind] = useState<Kind>("file"),
		[value, write] = useState(""),
		[error, fail] = useState(""),
		[busy, lock] = useState(false);
	const path = entry?.path ?? "";
	function start(k: Kind) {
		menu.current?.hidePopover();
		fail("");
		setKind(k);
		const prefix = entry?.dir ? `${path}/` : "";
		write(k === "move" ? path : prefix);
		requestAnimationFrame(() => {
			dialog.current?.showModal();
			const input = dialog.current?.querySelector("input");
			input?.focus();
			input?.setSelectionRange(
				k === "move" ? path.lastIndexOf("/") + 1 : prefix.length,
				input.value.length,
			);
		});
	}
	function show(btn: HTMLElement, selected?: Entry) {
		setEntry(selected);
		const r = btn.getBoundingClientRect(),
			m = menu.current;
		if (!m) return;
		m.style.left = `${Math.min(innerWidth - 244, Math.max(8, r.right - 220))}px`;
		m.style.top = `${Math.max(8, Math.min(innerHeight - 205, r.bottom + 3))}px`;
		m.showPopover();
	}
	async function submit() {
		if (busy) return;
		const p = value.trim().replaceAll("\\", "/");
		if (kind !== "trash" && !p) return;
		lock(true);
		fail("");
		try {
			await changeTree(
				kind === "move"
					? { kind, path, to: p }
					: { kind, path: kind === "trash" ? path : p },
			);
			dialog.current?.close();
		} catch (e) {
			fail(e instanceof Error ? e.message : String(e));
		} finally {
			lock(false);
		}
	}
	return (
		<>
			<Show value={show}>{children}</Show>
			<div ref={menu} popover="auto" className="menu tree-menu">
				{(!entry || entry.dir) && (
					<>
						<button type="button" onClick={() => start("file")}>
							<FilePlus2 />
							{labels.file}
						</button>
						<button type="button" onClick={() => start("folder")}>
							<FolderPlus />
							{labels.folder}
						</button>
					</>
				)}
				{entry && (
					<>
						<button type="button" onClick={() => start("move")}>
							<FolderInput />
							{labels.move}
						</button>
						<button
							type="button"
							className="danger"
							onClick={() => start("trash")}
						>
							<Trash2 />
							{labels.trash}
						</button>
					</>
				)}
			</div>
			<dialog
				ref={dialog}
				className="action-dialog"
				aria-label={labels[kind]}
				onCancel={(e) => {
					if (busy) e.preventDefault();
				}}
			>
				<form
					onSubmit={(e) => {
						e.preventDefault();
						void submit();
					}}
				>
					<div className="dialog-title">
						<h2>{labels[kind]}</h2>
						<button
							type="button"
							className="icon"
							aria-label={tr("Cancelar")}
							disabled={busy}
							onClick={() => dialog.current?.close()}
						>
							<X />
						</button>
					</div>
					{kind === "trash" ? (
						<p>
							{tr("¿Enviar")} <strong>{path}</strong>
							{entry?.dir ? tr(" y todo su contenido") : ""}{" "}
							{tr("a la papelera?")}
						</p>
					) : (
						<label>
							{tr("Ruta dentro del proyecto")}
							<input
								value={value}
								onChange={(e) => write(e.target.value)}
								required
								placeholder={tr("src/archivo.ts")}
								spellCheck={false}
							/>
						</label>
					)}
					{error && (
						<p role="alert" className="failure">
							{error}
						</p>
					)}
					<div className="dialog-buttons">
						<button
							type="button"
							className="button"
							disabled={busy}
							onClick={() => dialog.current?.close()}
						>
							{tr("Volver")}
						</button>
						<button
							type="submit"
							className={kind === "trash" ? "button danger" : "button primary"}
							disabled={busy}
						>
							{kind === "trash"
								? tr("Enviar a la papelera")
								: kind === "move"
									? tr("Aplicar")
									: tr("Crear")}
						</button>
					</div>
				</form>
			</dialog>
		</>
	);
}
