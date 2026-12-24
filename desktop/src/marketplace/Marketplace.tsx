import { BookOpen, Check, Music2, Palette, Search, Upload } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { tr, trx } from "../i18n";
import { manageExtension, useStore } from "../store";
import {
	active,
	type Change,
	compare,
	type Filter,
	findItems,
	type Item,
	incompatible,
	inspect,
	local,
	onWindows,
	permission,
} from "./catalog";
import "./marketplace.css";

const filters = [
	["all", tr("Todo")],
	["plugin", "Plugins"],
	["skill", "Skills"],
	["theme", tr("Temas")],
	["installed", tr("Instalados")],
] as const;
const rights = {
	"spotify.transport": tr(
		"Permite consultar la canción y la portada, pausar y cambiar de pista en Spotify para Windows.",
	),
	"appearance.colors": tr(
		"Cambia la paleta del editor y reemplaza el tema activo.",
	),
	"agent.builtin": tr(
		"Luma puede elegir esta guía según la tarea si activaste las buenas prácticas.",
	),
	"agent.readonly": tr(
		"Envía la guía al agente en modo de solo lectura al usar su comando con las buenas prácticas activas.",
	),
};
function Details({ item }: { item: Item }) {
	return (
		<>
			<small>
				{local(item)
					? trx`${item.author} · Archivo local`
					: tr("Covalos · Incluido")}{" "}
				· v{item.version}
			</small>
			<small>{rights[permission(item)]}</small>
			{item.kind === "skill" && "instructions" in item && (
				<>
					<code>/{item.id}</code>
					<details open={local(item)}>
						<summary>{tr("Instrucciones")}</summary>
						<p>{item.instructions}</p>
					</details>
				</>
			)}
			{item.kind === "theme" && (
				<div className="market-palette">
					{[
						item.colors.canvas,
						item.colors.surface,
						item.colors.panel,
						item.colors.accent,
					].map((color, index) => (
						<i
							key={["canvas", "surface", "panel", "accent"][index]}
							style={{ background: color }}
							title={color}
						/>
					))}
				</div>
			)}
		</>
	);
}
export function Marketplace() {
	const library = useStore((s) => s.extensions);
	const version = useStore((s) => s.version);
	const [filter, select] = useState<Filter>("all");
	const linked = useStore((s) => s.extensionSearch);
	const [query, search] = useState(linked);
	// A second link while this page is open replaces the search.
	useEffect(() => {
		if (!linked) return;
		search(linked);
		select("all");
	}, [linked]);
	const [preview, review] = useState<Awaited<ReturnType<typeof inspect>>>();
	const [error, fail] = useState("");
	const input = useRef<HTMLInputElement>(null);
	const items = findItems(library, filter, query);
	function apply(item: Item, action: Change) {
		try {
			manageExtension(item, action);
			fail("");
			if (preview) {
				review(undefined);
				select("installed");
				search(item.id);
			}
		} catch (e) {
			fail(e instanceof Error ? e.message : String(e));
		}
	}
	function row(item: Item, hash?: string) {
		const entry = library.find((e) => e.id === item.id);
		const enabled = active(library, item.id);
		const update = entry && compare(item.version, entry.version) > 0;
		const reason = incompatible(item, version, onWindows());
		const Icon =
			item.kind === "plugin"
				? Music2
				: item.kind === "theme"
					? Palette
					: BookOpen;
		return (
			<article className="setting" key={item.id} aria-label={item.name}>
				<div className="setting-text">
					<span className="market-title">
						<Icon />
						{item.name}
						{enabled && <Check aria-label={tr("Activo")} />}
					</span>
					<small>{item.summary}</small>
					<Details item={item} />
					{hash && <small>SHA-256 · {hash}</small>}
					{reason && <small>{reason}</small>}
				</div>
				<div className="market-actions">
					{hash && (
						<button
							type="button"
							className="button"
							onClick={() => {
								review(undefined);
								fail("");
							}}
						>
							{tr("Cancelar")}
						</button>
					)}
					{hash || !entry || update ? (
						<button
							className="button primary"
							type="button"
							disabled={!!reason}
							onClick={() => apply(item, "install")}
						>
							{entry ? tr("Actualizar") : tr("Instalar")}
						</button>
					) : (
						<button
							className="button"
							type="button"
							disabled={
								!enabled && (!!reason || entry.version !== item.version)
							}
							onClick={() => apply(item, enabled ? "disable" : "enable")}
						>
							{enabled ? tr("Desactivar") : tr("Activar")}
						</button>
					)}
					{entry && !hash && (
						<button
							type="button"
							className="button"
							onClick={() => apply(item, "remove")}
						>
							{tr("Desinstalar")}
						</button>
					)}
				</div>
			</article>
		);
	}
	return (
		<section className="market settings-section">
			{preview ? (
				<>
					<h3>{tr("Revisá el archivo antes de instalar")}</h3>
					<p>{tr("El autor declarado en este archivo no está verificado.")}</p>
				</>
			) : (
				<>
					<div className="market-tools">
						<label className="settings-search">
							<Search />
							<input
								type="search"
								aria-label={tr("Buscar extensiones")}
								placeholder={tr("Buscar extensiones")}
								value={query}
								onChange={(e) => search(e.target.value)}
							/>
						</label>
						<input
							hidden
							type="file"
							ref={input}
							accept=".json"
							onChange={async (e) => {
								const file = e.target.files?.[0];
								e.target.value = "";
								if (!file) return;
								fail("");
								try {
									review(await inspect(file));
								} catch (e) {
									fail(e instanceof Error ? e.message : String(e));
								}
							}}
						/>
						<button
							className="button"
							type="button"
							onClick={() => input.current?.click()}
						>
							<Upload />
							{tr("Importar archivo")}
						</button>
					</div>
					<div className="market-filters">
						{filters.map(([id, name]) => (
							<button
								type="button"
								key={id}
								aria-pressed={id === filter}
								onClick={() => {
									select(id);
									fail("");
								}}
							>
								{name}
							</button>
						))}
					</div>
				</>
			)}
			{error && <p role="alert">{error}</p>}
			<div>
				{preview
					? row(preview.item, preview.hash)
					: items.map((item) => row(item))}
			</div>
			{!preview && !items.length && (
				<p className="settings-empty">
					{tr("No hay extensiones que coincidan.")}
				</p>
			)}
		</section>
	);
}
