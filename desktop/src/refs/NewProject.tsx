import {
	Book,
	Building2,
	Folder,
	FolderGit2,
	FolderOpen,
	Search,
	User,
	X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { tr, trx } from "../i18n";
import { createProject } from "../store";
import { colors, emojis, FaceMark, icons } from "./faces";
import { type Accounts, type Repository, refs } from "./ipc";
import { type Face, looks, showNewProject, useNewProject } from "./store";

const plain: Face = { kind: "icon", value: "folder", color: colors[0] };

function ago(iso: string) {
	const h = (Date.now() - Date.parse(iso)) / 3600000;
	if (!Number.isFinite(h)) return "";
	if (h < 24) return `${Math.max(1, Math.round(h))} h`;
	return `${Math.round(h / 24)} d`;
}

/** A picture becomes a small square, so the storage stays small. */
async function shrink(file: File) {
	const bitmap = await createImageBitmap(file);
	const canvas = document.createElement("canvas");
	canvas.width = canvas.height = 64;
	const side = Math.min(bitmap.width, bitmap.height);
	canvas
		.getContext("2d")
		?.drawImage(
			bitmap,
			(bitmap.width - side) / 2,
			(bitmap.height - side) / 2,
			side,
			side,
			0,
			0,
			64,
			64,
		);
	bitmap.close();
	return canvas.toDataURL("image/png");
}

function FacePicker({
	face,
	change,
}: {
	face: Face;
	change: (f: Face) => void;
}) {
	const [tab, setTab] = useState<Face["kind"]>(face.kind);
	const [query, setQuery] = useState("");
	const [failed, setFailed] = useState("");
	const words = query.trim().toLowerCase();
	return (
		<div className="face-picker glass">
			<fieldset className="face-tabs" aria-label={tr("Tipo de marca")}>
				{(
					[
						["emoji", "Emoji"],
						["icon", tr("Íconos")],
						["image", tr("Imagen")],
					] as const
				).map(([key, label]) => (
					<button
						type="button"
						key={key}
						aria-pressed={tab === key}
						onClick={() => setTab(key)}
					>
						{label}
					</button>
				))}
			</fieldset>
			{tab === "icon" && (
				<>
					<input
						className="field"
						aria-label={tr("Buscar íconos")}
						placeholder={tr("Buscar íconos…")}
						value={query}
						onChange={(e) => setQuery(e.target.value)}
					/>
					<fieldset className="swatches" aria-label={tr("Color")}>
						{colors.map((c) => (
							<button
								type="button"
								key={c}
								aria-label={trx`Color ${c}`}
								aria-pressed={face.color === c}
								style={{ background: c }}
								onClick={() => change({ ...face, kind: "icon", color: c })}
							/>
						))}
					</fieldset>
					<div className="face-grid">
						{Object.entries(icons)
							.filter(([, [, label]]) => label.toLowerCase().includes(words))
							.map(([key, [Icon, label]]) => (
								<button
									type="button"
									key={key}
									aria-label={label}
									title={label}
									aria-pressed={face.kind === "icon" && face.value === key}
									onClick={() =>
										change({ kind: "icon", value: key, color: face.color })
									}
								>
									<Icon />
								</button>
							))}
					</div>
					<label className="custom-color">
						<span>{tr("Color personalizado")}</span>
						<input
							type="color"
							value={face.color}
							onChange={(e) => change({ ...face, color: e.target.value })}
						/>
						<code>{face.color.toUpperCase()}</code>
					</label>
				</>
			)}
			{tab === "emoji" && (
				<div className="face-grid emoji">
					{emojis.map((c) => (
						<button
							type="button"
							key={c}
							aria-pressed={face.value === c}
							onClick={() => change({ ...face, kind: "emoji", value: c })}
						>
							{c}
						</button>
					))}
				</div>
			)}
			{tab === "image" && (
				<label className="face-upload">
					<span>{tr("Elegí una imagen. Se recorta al centro.")}</span>
					<input
						type="file"
						accept="image/png,image/jpeg,image/webp,image/gif"
						onChange={(e) => {
							const file = e.target.files?.[0];
							if (!file) return;
							shrink(file).then(
								(value) => {
									setFailed("");
									change({ ...face, kind: "image", value });
								},
								() => setFailed(tr("No pude leer esa imagen.")),
							);
						}}
					/>
					{failed && <p role="alert">{failed}</p>}
				</label>
			)}
		</div>
	);
}

function Form() {
	const dialog = useRef<HTMLDialogElement>(null);
	const [source, setSource] = useState<"folder" | "github">("folder");
	const [name, setName] = useState("");
	const [face, setFace] = useState(plain);
	const [picking, setPicking] = useState(false);
	const [folder, setFolder] = useState("");
	const [accounts, setAccounts] = useState<Accounts | null>(null);
	const [owner, setOwner] = useState("");
	const [repos, setRepos] = useState<Repository[] | null>(null);
	const [repo, setRepo] = useState("");
	const [query, setQuery] = useState("");
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
	const github = source === "github";

	useEffect(() => {
		dialog.current?.showModal();
	}, []);
	useEffect(() => {
		if (!github || accounts) return;
		let alive = true;
		setError("");
		refs.accounts().then(
			(a) => {
				if (!alive) return;
				setAccounts(a);
				setOwner(a.login);
			},
			(e) => alive && setError(String(e)),
		);
		return () => {
			alive = false;
		};
	}, [github, accounts]);
	useEffect(() => {
		if (!owner) return;
		let alive = true;
		setRepos(null);
		setRepo("");
		setError("");
		refs.repos(owner).then(
			(list) => alive && setRepos(list),
			(e) => {
				if (!alive) return;
				setRepos([]);
				setError(String(e));
			},
		);
		return () => {
			alive = false;
		};
	}, [owner]);

	function close() {
		if (busy) void refs.cancel().catch(() => {});
		showNewProject(false);
	}
	async function choose() {
		try {
			const path = await refs.pickFolder();
			if (path) setFolder(path);
		} catch (e) {
			setError(String(e));
		}
	}
	const ready = !!folder && (!github || !!repo) && !busy;
	async function create() {
		if (!ready) return;
		setBusy(true);
		setError("");
		try {
			const id = await createProject(
				github
					? { kind: "github", owner, repo, folder: repo }
					: { kind: "folder" },
				name,
			);
			if (id) {
				looks.set({
					...looks.get(),
					[id]: { name: name.trim() || undefined, face },
				});
				showNewProject(false);
			}
		} catch (e) {
			setError(String(e));
		} finally {
			setBusy(false);
		}
	}
	const found = repos?.filter((r) =>
		r.name.toLowerCase().includes(query.trim().toLowerCase()),
	);
	return (
		<dialog
			ref={dialog}
			className="action-dialog new-project"
			aria-label={tr("Crear un proyecto")}
			onCancel={(e) => {
				e.preventDefault();
				if (picking) setPicking(false);
				else close();
			}}
		>
			<div className="dialog-title">
				<h2>{tr("Crear un proyecto")}</h2>
				<button
					type="button"
					className="icon"
					aria-label={tr("Cerrar")}
					onClick={close}
				>
					<X />
				</button>
			</div>
			<p className="meta">
				{github
					? tr(
							"Elegí un repositorio de tu cuenta o de una organización y se clona como proyecto.",
						)
					: tr("Elegí el nombre, el aspecto y la carpeta de origen.")}
			</p>
			<fieldset className="source-tabs" aria-label={tr("Origen")}>
				<button
					type="button"
					aria-pressed={!github}
					disabled={busy}
					onClick={() => {
						setSource("folder");
						setError("");
					}}
				>
					<Folder />
					{tr("Carpeta")}
				</button>
				<button
					type="button"
					aria-pressed={github}
					disabled={busy}
					onClick={() => setSource("github")}
				>
					<FolderGit2 />
					GitHub
				</button>
			</fieldset>
			{github && accounts && (
				<>
					<fieldset className="owners" aria-label={tr("Cuenta")}>
						{[accounts.login, ...accounts.orgs].map((o, i) => (
							<button
								type="button"
								key={o}
								aria-pressed={owner === o}
								disabled={busy}
								onClick={() => setOwner(o)}
							>
								{i ? <Building2 /> : <User />}
								{o}
							</button>
						))}
					</fieldset>
					<label className="repo-search">
						<Search />
						<input
							aria-label={tr("Buscar repositorio")}
							placeholder={tr("Buscar repositorio")}
							value={query}
							onChange={(e) => setQuery(e.target.value)}
						/>
					</label>
					<div className="repo-list">
						{!found && <p className="meta">{tr("Consultando a GitHub…")}</p>}
						{found?.length === 0 && (
							<p className="meta">{tr("No hay repositorios para mostrar.")}</p>
						)}
						{found?.map((r) => (
							<button
								type="button"
								key={r.name}
								aria-pressed={repo === r.name}
								disabled={busy}
								onClick={() => {
									setRepo(r.name);
									setName((n) => (!n || n === repo ? r.name : n));
								}}
							>
								<Book />
								<strong className="clip">{r.name}</strong>
								<small>{ago(r.updatedAt)}</small>
								<span className="clip">{r.description}</span>
							</button>
						))}
					</div>
				</>
			)}
			{github && !accounts && !error && (
				<p className="meta">{tr("Consultando a GitHub…")}</p>
			)}
			<span className="field-title">{tr("Nombre del proyecto")}</span>
			<div className="name-row">
				<button
					type="button"
					className="face-button"
					aria-label={tr("Elegir ícono")}
					aria-expanded={picking}
					onClick={() => setPicking(!picking)}
				>
					<FaceMark face={face} />
				</button>
				<input
					className="field"
					aria-label={tr("Nombre del proyecto")}
					placeholder={tr("Nombre del proyecto")}
					maxLength={80}
					value={name}
					onChange={(e) => setName(e.target.value)}
					onKeyDown={(e) => e.key === "Enter" && void create()}
				/>
				{picking && <FacePicker face={face} change={setFace} />}
			</div>
			<span className="field-title">
				{github ? tr("Dónde clonarlo") : tr("Carpeta de origen")}
			</span>
			<div className="folder-row">
				<Folder />
				<span className="clip" title={folder}>
					{folder || tr("Sin elegir")}
				</span>
				<button type="button" disabled={busy} onClick={() => void choose()}>
					<FolderOpen />
					{tr("Elegir carpeta")}
				</button>
			</div>
			{error && (
				<p className="ref-error" role="alert">
					{error}
				</p>
			)}
			<div className="dialog-buttons">
				<button type="button" className="button" onClick={close}>
					{tr("Cancelar")}
				</button>
				<button
					type="button"
					className="button primary"
					disabled={!ready}
					onClick={() => void create()}
				>
					{github
						? busy
							? tr("Clonando…")
							: tr("Clonar y crear")
						: tr("Crear proyecto")}
				</button>
			</div>
		</dialog>
	);
}

export function NewProject() {
	return useNewProject() ? <Form /> : null;
}
