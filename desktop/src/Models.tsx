import {
	Check,
	ChevronDown,
	Eye,
	PenLine,
	RefreshCw,
	Search,
	ShieldQuestion,
	SquareCode,
	SquareTerminal,
} from "lucide-react";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { tr, trx } from "./i18n";
import type { Model } from "./ipc";
import {
	forkWith,
	loadModels,
	type selection,
	setPrefs,
	useStore,
} from "./store";
import { textOnly } from "./workspace/adapters";

const levels: Record<string, string> = {
	none: tr("Sin razonar"),
	minimal: tr("Mínimo"),
	low: tr("Bajo"),
	medium: tr("Medio"),
	high: tr("Alto"),
	xhigh: tr("Muy alto"),
	max: tr("Máximo"),
	ultra: "Ultra",
};

export function Brand({ provider }: { provider: string }) {
	if (provider === "opencode") return <SquareCode aria-hidden="true" />;
	if (provider === "terminal") return <SquareTerminal aria-hidden="true" />;
	return <i className="mark-of" data-provider={provider} />;
}

/** Provider, model, reasoning and permissions of the next message, in one panel. */
export function Models({ choice }: { choice: ReturnType<typeof selection> }) {
	const providers = useStore((s) => s.providers);
	const prefs = useStore((s) => s.prefs);
	const thread = useStore((s) => s.threads.find((t) => t.id === s.thread));
	const catalog = useStore((s) => s.models);
	const failed = useStore((s) => s.modelsError);
	const [query, setQuery] = useState("");
	const [all, setAll] = useState(false);
	const panel = useRef<HTMLDivElement>(null);
	const search = useRef<HTMLInputElement>(null);
	// A conversation stays with the provider that knows it.
	const fork = useStore((s) => s.fork);
	const provider = thread?.provider ?? fork?.provider ?? prefs.provider;
	const plain = textOnly(provider);
	const approve = prefs.edits && prefs.approve;
	const models = catalog[provider];
	const label = providers.find((p) => p.key === provider)?.label;
	const ready = providers.some((p) => p.key === provider && p.ready);
	useEffect(() => {
		if (ready && !plain) void loadModels(provider);
	}, [provider, ready, plain]);

	const { model, effort, auto } = choice;
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	const matches = (models ?? []).filter((m) => {
		const text = `${m.name} ${m.id}`.toLowerCase();
		return words.every((w) => text.includes(w));
	});
	const rest =
		words.length || all ? 0 : matches.filter((m, i) => m.more || i > 8).length;
	const shown = rest ? matches.filter((m, i) => !m.more && i <= 8) : matches;
	const pick = (m: Model) =>
		setPrefs({
			models: { ...prefs.models, [provider]: m.id },
			...(!m.efforts.includes(prefs.efforts[provider] ?? "") && {
				efforts: { ...prefs.efforts, [provider]: "" },
			}),
		});
	const keys = (e: KeyboardEvent) => {
		const n = Number(e.key);
		if ((e.ctrlKey || e.metaKey) && n >= 1 && n <= shown.length) {
			e.preventDefault();
			pick(shown[n - 1]);
			panel.current?.hidePopover();
		} else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
			const list = [
				...(panel.current?.querySelectorAll<HTMLElement>(
					".model-list input, .model-list > button",
				) ?? []),
			];
			const at = list.indexOf(document.activeElement as HTMLElement);
			if (at < 0) return;
			e.preventDefault();
			list[at + (e.key === "ArrowDown" ? 1 : -1)]?.focus();
		} else if (e.key === "Enter" && e.target === search.current && shown[0]) {
			e.preventDefault();
			pick(shown[0]);
			panel.current?.hidePopover();
		}
	};
	return (
		<>
			<button
				type="button"
				className="model-button"
				popoverTarget="models"
				title={tr("Modelo, razonamiento y permisos")}
			>
				<Brand provider={provider} />
				<span className="clip">{model?.name ?? label}</span>
				{effort && <small>{levels[effort]}</small>}
				<ChevronDown />
			</button>
			<div
				className="menu glass models"
				id="models"
				role="dialog"
				aria-label={tr("Modelo, razonamiento y permisos")}
				popover="auto"
				ref={panel}
				onKeyDown={keys}
				// At once: a shortcut pressed right after opening must find it ready.
				onBeforeToggle={(e) => {
					if (e.newState === "open") return;
					setQuery("");
					setAll(false);
				}}
			>
				<fieldset className="provider-rail" aria-label={tr("Proveedor")}>
					{providers.map((p) => (
						<button
							type="button"
							key={p.key}
							aria-pressed={p.key === provider}
							aria-label={p.label}
							disabled={!p.ready || (!!thread && p.key !== provider)}
							title={
								!p.ready
									? trx`${p.label}: sin instalar`
									: thread && p.key !== provider
										? tr("Empezá una tarea nueva para cambiar de proveedor")
										: p.label
							}
							onClick={() =>
								fork ? forkWith(p.key) : setPrefs({ provider: p.key })
							}
						>
							<Brand provider={p.key} />
						</button>
					))}
				</fieldset>
				{plain && (
					<p className="model-note ws-plain">
						{label}{" "}
						{tr(
							"recibe el texto y las citas de esta conversación. En «Aprobar», Covalos te muestra los cambios que proponga antes de aplicarlos.",
						)}
					</p>
				)}
				<div className="model-list" hidden={plain}>
					<div>
						{!plain && (
							<button
								className="auto-model"
								type="button"
								aria-pressed={auto}
								title={tr(
									"Elige entre los modelos de este proveedor según el pedido. Si elegís uno, queda fijo.",
								)}
								onClick={() =>
									setPrefs({
										models: { ...prefs.models, [provider]: "" },
										efforts: { ...prefs.efforts, [provider]: "" },
									})
								}
							>
								{tr("Automático")}{" "}
								<small>
									{prefs.profile === "save"
										? tr("Ahorro")
										: prefs.profile === "quality"
											? tr("Máxima calidad")
											: tr("Equilibrado")}
								</small>
								{auto && <Check />}
							</button>
						)}
					</div>
					<label className="model-search">
						<Search />
						<input
							ref={(el) => {
								search.current = el;
								el?.setAttribute("autofocus", "");
							}}
							value={query}
							placeholder={tr("Buscar modelos")}
							aria-label={tr("Buscar modelos")}
							onChange={(e) => setQuery(e.target.value)}
						/>
					</label>
					{failed && !models ? (
						<div className="model-note" role="alert">
							<p>{failed}</p>
							<button
								type="button"
								className="button"
								onClick={() => void loadModels(provider)}
							>
								<RefreshCw />
								{tr("Reintentar")}
							</button>
						</div>
					) : !models ? (
						<p className="model-note" role="status">
							{ready
								? trx`Consultando a ${label}.`
								: trx`${label} no está instalado.`}
						</p>
					) : shown.length === 0 ? (
						<p className="model-note">{tr("Ningún modelo coincide.")}</p>
					) : (
						shown.map((m, i) => (
							<button
								type="button"
								key={m.id}
								aria-pressed={!auto && m === model}
								onClick={() => pick(m)}
							>
								<Brand provider={provider} />
								<span className="clip">{m.name}</span>
								{m === model && <Check />}
								{i < 9 && <kbd>Ctrl+{i + 1}</kbd>}
							</button>
						))
					)}
					{rest > 0 && (
						<button type="button" className="more" onClick={() => setAll(true)}>
							{tr("Mostrar más")}
						</button>
					)}
				</div>
				<fieldset
					className="efforts"
					aria-label={tr("Razonamiento")}
					hidden={plain}
				>
					<p>
						{tr("Razonamiento")} <small className="clip">{model?.name}</small>
					</p>
					{model?.efforts.map((e) => (
						<button
							type="button"
							key={e}
							aria-pressed={e === effort}
							onClick={() =>
								setPrefs({
									models: { ...prefs.models, [provider]: model.id },
									efforts: { ...prefs.efforts, [provider]: e },
								})
							}
						>
							<span>{levels[e]}</span>
							{e === model.defaultEffort && <small>{tr("Habitual")}</small>}
							{e === effort && <Check />}
						</button>
					))}
					{model && !model.efforts.length && (
						<p className="model-note">{tr("Este modelo no tiene niveles.")}</p>
					)}
				</fieldset>
				<fieldset className="segmented access-mode" aria-label={tr("Permisos")}>
					<button
						type="button"
						aria-pressed={!prefs.edits || (plain && !approve)}
						onClick={() => setPrefs({ edits: false })}
					>
						<Eye />
						{tr("Solo leer")}
					</button>
					<button
						type="button"
						aria-pressed={approve}
						title={tr("Revisá cada cambio antes de permitirlo una vez")}
						onClick={() => setPrefs({ edits: true, approve: true })}
					>
						<ShieldQuestion />
						{tr("Aprobar")}
					</button>
					<button
						type="button"
						aria-pressed={!plain && prefs.edits && !approve}
						disabled={plain}
						onClick={() => setPrefs({ edits: true, approve: false })}
					>
						<PenLine />
						{tr("Puede editar")}
					</button>
				</fieldset>
			</div>
		</>
	);
}
