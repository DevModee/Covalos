import {
	Bell,
	Bot,
	ChartColumn,
	ChevronRight,
	Code,
	Database,
	Info,
	Keyboard,
	type LucideIcon,
	MessageSquare,
	Minus,
	Palette,
	Plus,
	Puzzle,
	RotateCcw,
	Search,
	Settings2,
	Smile,
	Terminal,
	X,
} from "lucide-react";
import {
	Fragment,
	type ReactNode,
	useEffect,
	useId,
	useRef,
	useState,
} from "react";
import { chime } from "./alerts";
import { tr, trx } from "./i18n";
import {
	type Action,
	actions,
	clash,
	comboFrom,
	comboOf,
	fixed,
	readable,
} from "./keys";
import { Luma } from "./Luma";
import { Mark } from "./Mark";
import { Brand } from "./Models";
import { ModeMark } from "./ModeMark";
import { Marketplace } from "./marketplace/Marketplace";
import { type Category, categories, type Option, options } from "./options";
import { defaults, type Prefs } from "./prefs";
import { RULE, RULES, saveRules, useRules } from "./presence";
import { forgetSessions } from "./session";
import { type Mode, resetPrefs, setPrefs, useStore } from "./store";
import { Usage } from "./Usage";
import "./styles/settings.css";

const icons: Record<Category, LucideIcon> = {
	general: Settings2,
	look: Palette,
	alerts: Bell,
	keys: Keyboard,
	editor: Code,
	terminal: Terminal,
	luma: Smile,
	chat: MessageSquare,
	agents: Bot,
	usage: ChartColumn,
	marketplace: Puzzle,
	data: Database,
	about: Info,
};
const plain = (text: string) =>
	text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
/** The page a person was on, for the next time in this session. */
let last: Category = "general";

export function Settings({
	start,
	onClose,
}: {
	start?: Category;
	onClose: () => void;
}) {
	const ref = useRef<HTMLDialogElement>(null);
	const search = useRef<HTMLInputElement>(null);
	const page = useRef<HTMLDivElement>(null);
	const [at, setAt] = useState<Category>(start ?? last);
	const [query, setQuery] = useState("");
	const prefs = useStore((s) => s.prefs);
	useEffect(() => {
		ref.current?.showModal();
		ref.current?.querySelector<HTMLElement>("[aria-current=page]")?.focus();
	}, []);
	const go = (next: Category) => {
		last = next;
		setAt(next);
		setQuery("");
		page.current?.scrollTo({ top: 0 });
	};
	const words = plain(query).split(/\s+/).filter(Boolean);
	const found = words.length
		? categories.flatMap(([id, name]) =>
				(options[id] ?? [])
					.filter((o) => {
						const text = plain(
							`${name} ${o.group} ${o.title} ${o.detail} ${o.kind === "choice" ? o.choices.map(([, l]) => l).join(" ") : ""}`,
						);
						return words.every((w) => text.includes(w));
					})
					.map((o) => ({ ...o, group: name })),
			)
		: null;
	const shown = found ?? options[at] ?? [];
	const changed = (options[at] ?? []).filter(
		(o) => prefs[o.key] !== defaults[o.key],
	);
	const workspace = useStore((s) => s.view?.workspace.id);
	const projectChecks =
		at === "luma" && !!workspace && !!prefs.verifyProjects[workspace];
	const resettable =
		projectChecks ||
		(at === "keys" ? Object.keys(prefs.keys).length > 0 : changed.length > 0);
	const name = categories.find(([id]) => id === at)?.[1];
	return (
		<dialog
			ref={ref}
			onClose={onClose}
			className="settings"
			aria-labelledby="settings-title"
			onKeyDown={(e) => {
				if (
					e.key !== "/" ||
					(e.target as Element).closest(
						"input:not([type=checkbox]), .recording",
					)
				)
					return;
				e.preventDefault();
				search.current?.focus();
			}}
		>
			<div className="settings-nav">
				<label className="settings-search">
					<Search />
					<input
						ref={search}
						aria-label={tr("Buscar un ajuste")}
						placeholder={tr("Buscar")}
						value={query}
						onChange={(e) => setQuery(e.target.value)}
						onKeyDown={(e) => {
							if (e.key !== "Escape" || !query) return;
							e.preventDefault();
							setQuery("");
						}}
					/>
					<kbd>/</kbd>
				</label>
				<ul>
					{categories.map(([id, label, group], i) => {
						const Icon = icons[id];
						return (
							<Fragment key={id}>
								{group && group !== categories[i - 1][2] && (
									<li className="settings-group">{group}</li>
								)}
								<li>
									<button
										type="button"
										aria-current={!found && at === id ? "page" : undefined}
										title={label}
										onClick={() => go(id)}
									>
										<Icon />
										<span>{label}</span>
									</button>
								</li>
							</Fragment>
						);
					})}
				</ul>
			</div>
			<div className="settings-main">
				<div className="settings-bar">
					<h2 id="settings-title">{tr("Ajustes")}</h2>
					<i>/</i>
					<strong className="clip">{found ? tr("Resultados") : name}</strong>
					{!found && resettable && (
						<button
							type="button"
							className="settings-reset"
							onClick={() => {
								ref.current
									?.querySelector<HTMLElement>("[aria-current=page]")
									?.focus();
								if (at === "keys") setPrefs({ keys: {} });
								else {
									resetPrefs(changed.map((o) => o.key));
									if (projectChecks && workspace) {
										const trusted = { ...prefs.verifyProjects };
										delete trusted[workspace];
										setPrefs({ verifyProjects: trusted });
									}
								}
							}}
						>
							<RotateCcw />
							<span>{tr("Restaurar esta página")}</span>
						</button>
					)}
					<button
						type="button"
						className="icon"
						aria-label={tr("Cerrar")}
						onClick={() => ref.current?.close()}
					>
						<X />
					</button>
				</div>
				<div className="settings-page" ref={page}>
					{at === "editor" && !found && <Sample />}
					<Groups list={shown} prefs={prefs} />
					{found && !found.length && (
						<p className="settings-empty">
							{tr("Ningún ajuste coincide con «")}
							{query}».
						</p>
					)}
					{!found && at === "alerts" && (
						<Section title={tr("Probar")}>
							<Row
								title={tr("Sonido")}
								detail={tr("Así suena cuando Luma termina.")}
							>
								<button type="button" className="button" onClick={chime}>
									{tr("Escuchar")}
								</button>
							</Row>
						</Section>
					)}
					{!found && at === "chat" && <Starter />}
					{!found && at === "luma" && (
						<>
							<ProjectRules />
							<Verification />
						</>
					)}
					{!found && at === "luma" && <Portrait />}
					{!found && at === "agents" && <Agents />}
					{!found && at === "usage" && <Usage />}
					{!found && at === "marketplace" && <Marketplace />}
					{!found && at === "keys" && <Keys />}
					{!found && at === "data" && <Data />}
					{!found && at === "about" && <About onKeys={() => go("keys")} />}
				</div>
			</div>
		</dialog>
	);
}

function Groups({ list, prefs }: { list: Option[]; prefs: Prefs }) {
	const names = [...new Set(list.map((o) => o.group))];
	return names.map((name) => (
		<Section title={name} key={name}>
			{list
				.filter((o) => o.group === name)
				.map((o) => (
					<Setting key={o.key} option={o} value={prefs[o.key]} />
				))}
		</Section>
	));
}
function Section({ title, children }: { title: string; children: ReactNode }) {
	return (
		<section className="settings-section">
			<h3>{title}</h3>
			<div>{children}</div>
		</section>
	);
}
function Row({
	mark,
	title,
	detail,
	children,
	id,
	reset,
}: {
	mark?: ReactNode;
	title: string;
	detail?: ReactNode;
	children?: ReactNode;
	id?: string;
	reset?: (() => void) | false;
}) {
	return (
		<div className="setting">
			{mark && <span className="setting-mark">{mark}</span>}
			<div className="setting-text">
				<span id={id}>{title}</span>
				{reset && (
					<button
						type="button"
						className="setting-reset"
						aria-label={trx`Restaurar ${title}`}
						title={tr("Volver al valor original")}
						onClick={(e) => {
							// This button is about to go away: the focus stays in the row.
							e.currentTarget
								.closest(".setting")
								?.querySelector<HTMLElement>(
									":scope > :last-child:is(input, button), :scope > :last-child button:enabled",
								)
								?.focus();
							reset();
						}}
					>
						<RotateCcw />
					</button>
				)}
				{detail && <small>{detail}</small>}
			</div>
			{children}
		</div>
	);
}

function Setting({ option: o, value }: { option: Option; value: unknown }) {
	const id = useId();
	const set = (v: unknown) => setPrefs({ [o.key]: v });
	return (
		<Row
			id={id}
			title={o.title}
			detail={o.detail}
			reset={value !== defaults[o.key] && (() => resetPrefs([o.key]))}
		>
			{o.kind === "switch" ? (
				<input
					type="checkbox"
					role="switch"
					className="switch"
					aria-labelledby={id}
					checked={value as boolean}
					aria-checked={value as boolean}
					onChange={(e) => set(e.target.checked)}
				/>
			) : o.kind === "number" ? (
				<div className="stepper">
					<button
						type="button"
						aria-label={trx`Bajar ${o.title}`}
						disabled={(value as number) <= o.min}
						onClick={() => set(Math.max(o.min, (value as number) - o.step))}
					>
						<Minus />
					</button>
					<output aria-labelledby={id}>
						{String(value)}
						{o.unit && <small>{o.unit}</small>}
					</output>
					<button
						type="button"
						aria-label={trx`Subir ${o.title}`}
						disabled={(value as number) >= o.max}
						onClick={() => set(Math.min(o.max, (value as number) + o.step))}
					>
						<Plus />
					</button>
				</div>
			) : (
				<fieldset className="segmented" aria-labelledby={id}>
					{o.choices.map(([v, label]) => (
						<button
							type="button"
							key={v}
							aria-pressed={value === v}
							onClick={() => set(v)}
						>
							{o.key === "startMode" && <ModeMark mode={v as Mode} />}
							{o.key === "accent" && <span className="swatch" data-color={v} />}
							{label}
						</button>
					))}
				</fieldset>
			)}
		</Row>
	);
}

/** Uses the same variables as the editor, so it shows the exact result. */
function Sample() {
	return (
		<pre className="settings-sample" aria-hidden="true">
			<b>export const</b> <em>total</em> = (lines: <u>Line</u>[]) {"=>"}
			{"\n    "}lines.<em>reduce</em>((sum, l) {"=>"} sum + l.price *
			l.quantity, <s>0</s>);
		</pre>
	);
}
function Portrait() {
	return (
		<div className="settings-luma">
			<Luma mood="idle" size={84} watch />
			<p>
				{tr(
					"Así se mueve con estos ajustes. Cuando escribe, deja la conversación y va junto al cursor.",
				)}
			</p>
		</div>
	);
}

/** What Luma remembers of this project. It goes, in sight, with the first message of each task. */
function ProjectRules() {
	const project = useStore((s) => s.view?.workspace);
	const rules = useRules();
	const [text, setText] = useState("");
	if (!project) return null;
	const add = () => {
		if (!text.trim()) return;
		saveRules(project.id, [...rules, text]);
		setText("");
	};
	return (
		<>
			<Section title={trx`Memoria de ${project.name}`}>
				{rules.map((rule) => (
					<div className="rule" key={rule}>
						<input
							defaultValue={rule}
							maxLength={RULE}
							aria-label={trx`Editar la preferencia ${rule}`}
							onKeyDown={(e) => {
								if (e.key === "Enter") e.currentTarget.blur();
							}}
							onBlur={(e) =>
								saveRules(
									project.id,
									rules.map((r) => (r === rule ? e.target.value : r)),
								)
							}
						/>
						<button
							type="button"
							className="icon"
							aria-label={trx`Quitar la preferencia ${rule}`}
							title={tr("Quitar")}
							onClick={() =>
								saveRules(
									project.id,
									rules.filter((r) => r !== rule),
								)
							}
						>
							<X />
						</button>
					</div>
				))}
				{rules.length < RULES && (
					<div className="rule">
						<input
							value={text}
							maxLength={RULE}
							aria-label={tr("Preferencia nueva")}
							placeholder={tr("Por ejemplo: respondé siempre en español")}
							onChange={(e) => setText(e.target.value)}
							onKeyDown={(e) => e.key === "Enter" && add()}
						/>
						<button
							type="button"
							className="button"
							disabled={!text.trim()}
							onClick={add}
						>
							{tr("Agregar")}
						</button>
					</div>
				)}
			</Section>
			<p className="settings-note">
				{tr(
					"Van a la vista con el primer mensaje de cada tarea nueva, y ahí mismo se pueden quitar. Quedan en esta computadora.",
				)}
			</p>
		</>
	);
}

function Verification() {
	const project = useStore((s) => s.view?.workspace);
	const trusted = useStore((s) => s.prefs.verifyProjects);
	const id = useId();
	if (!project) return null;
	const current = trusted[project.id] ?? "off";
	const reset = () => {
		const saved = { ...trusted };
		delete saved[project.id];
		setPrefs({ verifyProjects: saved });
	};
	return (
		<Section title={trx`Verificación en ${project.name}`}>
			<Row
				id={id}
				title={tr("Después de editar")}
				reset={current !== "off" && reset}
				detail={tr(
					"Solo diagnóstico revisa conflictos, dependencias y archivos abiertos. Las otras opciones ejecutan comandos del proyecto. Usalas únicamente si confiás en esta carpeta.",
				)}
			>
				<fieldset className="segmented" aria-labelledby={id}>
					{(
						[
							["off", tr("Solo diagnóstico")],
							["fast", tr("Tipos y estilo")],
							["full", tr("Con pruebas")],
						] as const
					).map(([key, label]) => (
						<button
							key={key}
							type="button"
							aria-pressed={current === key}
							onClick={() =>
								key === "off"
									? reset()
									: setPrefs({
											verifyProjects: { ...trusted, [project.id]: key },
										})
							}
						>
							{label}
						</button>
					))}
				</fieldset>
			</Row>
		</Section>
	);
}
const STARTER = 4000;
/** What every new conversation starts with, already written. One for all, or one by project. */
function Starter() {
	const project = useStore((s) => s.view?.workspace);
	const { starter, starters } = useStore((s) => s.prefs);
	const id = project?.id ?? "";
	const own = starters[id];
	const [other, setOther] = useState(!!own);
	const at = other ? "own" : own === undefined ? "same" : "none";
	const save = (text?: string) => {
		const { [id]: _, ...rest } = starters;
		setPrefs({
			starters: text === undefined ? rest : { ...rest, [id]: text },
		});
	};
	return (
		<>
			<Section title={tr("Mensaje inicial")}>
				<div className="starter">
					<textarea
						value={starter}
						maxLength={STARTER}
						rows={3}
						aria-label={tr("Mensaje inicial de todos los proyectos")}
						placeholder={tr(
							"Por ejemplo: leé AGENTS.md y las skills del proyecto antes de empezar.",
						)}
						onChange={(e) => setPrefs({ starter: e.target.value })}
					/>
				</div>
				{project && (
					<Row
						title={trx`En ${project.name}`}
						detail={tr("Puede tener el suyo.")}
						reset={
							own !== undefined &&
							(() => {
								setOther(false);
								save();
							})
						}
					>
						<fieldset
							className="segmented"
							aria-label={trx`Mensaje inicial en ${project.name}`}
						>
							{(
								[
									["same", tr("El mismo")],
									["own", tr("Otro")],
									["none", tr("Ninguno")],
								] as const
							).map(([key, label]) => (
								<button
									type="button"
									key={key}
									aria-pressed={at === key}
									onClick={() => {
										setOther(key === "own");
										if (key === "same") save();
										else save(key === "own" ? own || starter : "");
									}}
								>
									{label}
								</button>
							))}
						</fieldset>
					</Row>
				)}
				{project && other && (
					<div className="starter">
						<textarea
							value={own ?? ""}
							maxLength={STARTER}
							rows={3}
							aria-label={trx`Mensaje inicial de ${project.name}`}
							placeholder={tr("Solo para este proyecto")}
							onChange={(e) => save(e.target.value)}
						/>
					</div>
				)}
			</Section>
			<p className="settings-note">
				{tr(
					"Aparece escrito en cada chat nuevo, listo para enviar, completar o borrar.",
				)}
			</p>
		</>
	);
}

function Agents() {
	const providers = useStore((s) => s.providers);
	const chosen = useStore((s) => s.prefs.provider);
	return (
		<>
			<Section title={tr("Agente para tareas nuevas")}>
				{providers.map((p) => (
					<Row
						key={p.key}
						mark={<Brand provider={p.key} />}
						title={p.label}
						detail={
							!p.ready
								? tr(
										"No lo encontré. Instalalo, iniciá sesión en su terminal y volvé a abrir Covalos.",
									)
								: p.key === "codex" || p.key === "claude-code"
									? tr(
											"Listo. En «Aprobar» podés revisar sus solicitudes sin salir de donde estás.",
										)
									: tr(
											"Listo. En «Aprobar» podés aplicar sus propuestas de texto desde Covalos.",
										)
						}
					>
						<button
							type="button"
							className="button"
							disabled={!p.ready || p.key === chosen}
							onClick={() => setPrefs({ provider: p.key })}
						>
							{p.key === chosen ? tr("En uso") : tr("Usar")}
						</button>
					</Row>
				))}
			</Section>
			<p className="settings-note">
				{tr(
					"Elegí «Aprobar» junto al mensaje para revisar los cambios. Cada permiso vale una sola vez y solo en el proyecto abierto.",
				)}
			</p>
		</>
	);
}

function Keys() {
	const custom = useStore((s) => s.prefs.keys);
	const [editing, edit] = useState<Action | null>(null);
	const [error, setError] = useState("");
	const field = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		if (editing) field.current?.focus();
	}, [editing]);
	const save = (action: Action, combo: string) => {
		const { [action]: _, ...rest } = custom;
		const original = actions.find(([id]) => id === action)?.[2];
		setPrefs({
			keys: combo === original ? rest : { ...rest, [action]: combo },
		});
	};
	return (
		<>
			<Section title={tr("De la ventana")}>
				{actions.map(([id, label, original]) => (
					<Row
						key={id}
						title={label}
						detail={
							editing === id
								? error || tr("Apretá la combinación nueva. Esc cancela.")
								: undefined
						}
						reset={
							custom[id] !== undefined &&
							(() => {
								const why = clash(id, original);
								if (why) {
									edit(id);
									setError(why);
								} else save(id, original);
							})
						}
					>
						<button
							type="button"
							ref={editing === id ? field : undefined}
							className={editing === id ? "combo recording" : "combo"}
							aria-label={trx`Cambiar el atajo de ${label}`}
							title={tr("Cambiar")}
							onClick={() => {
								setError("");
								edit(id);
							}}
							onBlur={() => editing === id && edit(null)}
							onKeyDown={(e) => {
								if (editing !== id || e.key === "Tab") return;
								e.preventDefault();
								e.stopPropagation();
								if (e.key === "Escape") return edit(null);
								const combo = comboFrom(e.nativeEvent);
								if (!combo) return;
								const why = clash(id, combo);
								setError(why);
								if (why) return;
								save(id, combo);
								edit(null);
							}}
						>
							{editing === id ? (
								tr("Escuchando…")
							) : (
								<Combo keys={comboOf(id)} />
							)}
						</button>
					</Row>
				))}
			</Section>
			<Section title={tr("Del editor")}>
				{fixed.map(([label, combo]) => (
					<Row key={label} title={label}>
						<span className="combo">
							<Combo keys={combo} />
						</span>
					</Row>
				))}
			</Section>
		</>
	);
}
const Combo = ({ keys }: { keys: string }) =>
	readable(keys)
		.split("+")
		.map((k) => <kbd key={k}>{k}</kbd>);

function Data() {
	const [done, setDone] = useState("");
	return (
		<>
			<Section title={tr("Qué guarda Covalos")}>
				<Row
					title={tr("Conversaciones")}
					detail={tr(
						"Quedan en una base local de esta computadora, separadas por cuenta y proyecto.",
					)}
				/>
				<Row
					title={tr("Credenciales")}
					detail={tr(
						"Covalos no las ve ni las guarda. Cada agente usa la sesión de su propio programa.",
					)}
				/>
				<Row
					title={tr("Uso y límites")}
					detail={tr(
						"Guarda solo cantidades de tokens, con su modelo y su hora. De los registros de cada programa no copia ningún texto.",
					)}
				/>
				<Row
					title={tr("Lo que se envía")}
					detail={tr(
						"El pedido y sus adjuntos. Según tus ajustes se agregan preferencias, guías, un resumen, ubicaciones del mapa y diagnósticos breves. El mapa y el resumen se calculan acá.",
					)}
				/>
			</Section>
			<Section title={tr("Restablecer")}>
				<Row
					title={tr("Distribución de los proyectos")}
					detail={
						done ||
						tr(
							"Olvida pestañas, anchos y modos guardados. No toca archivos ni conversaciones.",
						)
					}
				>
					<button
						type="button"
						className="button"
						onClick={() => {
							const n = forgetSessions();
							setDone(
								n === 1
									? tr("Olvidé 1 proyecto.")
									: trx`Olvidé ${n} proyectos.`,
							);
						}}
					>
						{tr("Olvidar")}
					</button>
				</Row>
				<Row
					title={tr("Todos los ajustes")}
					detail={tr(
						"Vuelven a sus valores originales, también los atajos. El modelo elegido se conserva.",
					)}
				>
					<button
						type="button"
						className="button"
						onClick={() => {
							if (
								!confirm(
									tr("¿Volver todos los ajustes a sus valores originales?"),
								)
							)
								return;
							resetPrefs([
								...Object.values(options)
									.flat()
									.map((o) => o.key),
								"keys",
								"verifyProjects",
							]);
						}}
					>
						{tr("Restaurar todo")}
					</button>
				</Row>
			</Section>
		</>
	);
}
function About({ onKeys }: { onKeys: () => void }) {
	const version = useStore((s) => s.version);
	return (
		<div className="settings-about">
			<Mark />
			<strong>Covalos</strong>
			<span>
				{tr("Versión")} {version}
			</span>
			<p>
				{tr(
					"Un editor para trabajar con tu código, y con Luma cuando la necesitás.",
				)}
			</p>
			<button type="button" className="button" onClick={onKeys}>
				{tr("Ver los atajos")}
				<ChevronRight />
			</button>
		</div>
	);
}
