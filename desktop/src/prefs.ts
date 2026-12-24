import type { Profile } from "./assist/plan";
import type { Colors } from "./marketplace/catalog";
import { all } from "./options";

export type Prefs = {
	theme: "dark" | "dim" | "light" | "system";
	accent: "lime" | "ice" | "peach";
	density: "compact" | "normal" | "relaxed";
	text: "normal" | "large";
	round: "less" | "normal" | "more";
	motion: "normal" | "quick" | "off";
	contrast: boolean;
	icons: boolean;
	glass: boolean;
	/** What the window opens with: Luma, or the last thing that was open. */
	welcome: "luma" | "last";
	startMode: "ade" | "ide";
	restore: boolean;
	homeFiles: boolean;
	nav: boolean;
	/** The list of files beside the open one. */
	tree: boolean;
	others: boolean;
	settled: boolean;
	/** Tasks of several projects are listed under each one. */
	byProject: boolean;
	/** Ask whether the installed CLIs have a newer version. */
	cliUpdates: boolean;
	confirmRemove: boolean;
	confirmTerminal: boolean;
	toast: boolean;
	flash: boolean;
	sound: boolean;
	codeSize: number;
	codeFont: "jetbrains" | "cascadia" | "consolas";
	codeLine: "tight" | "normal" | "loose";
	ligatures: boolean;
	wrap: boolean;
	lineNumbers: boolean;
	activeLine: boolean;
	matches: boolean;
	crumbs: boolean;
	indent: "auto" | "tab" | "2" | "4";
	tabSize: number;
	brackets: boolean;
	ghost: boolean;
	ghostDelay: number;
	lint: boolean;
	askLuma: boolean;
	autosave: "off" | "blur" | "delay";
	trim: boolean;
	tidyAgent: boolean;
	finalLine: boolean;
	diffFold: boolean;
	termSize: number;
	termCursor: "bar" | "block" | "underline";
	termBlink: boolean;
	termScroll: "1000" | "4000" | "10000" | "50000";
	termCopy: boolean;
	follow: boolean;
	pace: "flow" | "instant";
	dock: "folded" | "open" | "wide";
	gaze: boolean;
	/** Luma points at errors, checks and what repeats. */
	presence: boolean;
	float: boolean;
	/** Written beforehand in every new conversation. */
	starter: string;
	/** The one of a project, by workspace. Empty means none there. */
	starters: Record<string, string>;
	brief: boolean;
	hints: boolean;
	/** Messages go with a request to be asked what is missing first. */
	ask: boolean;
	profile: Profile;
	splitTasks: boolean;
	projectHints: boolean;
	textHints: boolean;
	guideSkills: boolean;
	turnMinutes: "0" | "2" | "5" | "15" | "30";
	inputLimit: "0" | "4000" | "8000" | "16000" | "32000";
	/** Explicit trust for running scripts, per project. */
	verifyProjects: Record<string, "off" | "fast" | "full">;
	compact: "auto" | "ask" | "off";
	enter: "enter" | "ctrl";
	chatWidth: "normal" | "wide";
	grouped: boolean;
	usage: boolean;
	rail: boolean;
	provider: string;
	edits: boolean;
	approve: boolean;
	/** Dollars a turn may spend. Zero has no limit. */
	budget: "0" | "0.5" | "1" | "3" | "10";
	/** Chosen model and reasoning by provider. Missing means the provider's default. */
	models: Record<string, string>;
	efforts: Record<string, string>;
	/** Shortcuts that differ from the original ones, by action. */
	keys: Record<string, string>;
};
export const defaults: Prefs = {
	theme: "dark",
	accent: "lime",
	density: "normal",
	text: "normal",
	round: "normal",
	motion: "normal",
	contrast: false,
	icons: true,
	glass: true,
	welcome: "luma",
	startMode: "ade",
	restore: true,
	homeFiles: true,
	nav: true,
	tree: true,
	others: true,
	settled: true,
	byProject: true,
	cliUpdates: true,
	confirmRemove: true,
	confirmTerminal: false,
	toast: true,
	flash: true,
	sound: false,
	codeSize: 13,
	codeFont: "jetbrains",
	codeLine: "normal",
	ligatures: false,
	wrap: true,
	lineNumbers: true,
	activeLine: true,
	matches: true,
	crumbs: true,
	indent: "auto",
	tabSize: 4,
	brackets: true,
	ghost: true,
	ghostDelay: 160,
	lint: true,
	askLuma: true,
	autosave: "off",
	trim: false,
	tidyAgent: false,
	finalLine: false,
	diffFold: true,
	termSize: 13,
	termCursor: "bar",
	termBlink: false,
	termScroll: "4000",
	termCopy: false,
	follow: true,
	pace: "flow",
	dock: "folded",
	gaze: true,
	presence: true,
	float: true,
	starter: "",
	starters: {},
	brief: true,
	hints: true,
	ask: false,
	profile: "balanced",
	splitTasks: true,
	projectHints: true,
	textHints: false,
	guideSkills: true,
	turnMinutes: "0",
	inputLimit: "0",
	verifyProjects: {},
	compact: "auto",
	enter: "enter",
	chatWidth: "normal",
	grouped: true,
	usage: true,
	rail: true,
	provider: "claude-code",
	edits: true,
	approve: false,
	budget: "0",
	models: {},
	efforts: {},
	keys: {},
};
const KEY = "covalos.ui.1";

/** What was saved can come from another version, so every value has to fit its setting. */
function fits(key: string, value: unknown) {
	const option = all.find((o) => o.key === key);
	if (option?.kind === "choice")
		return option.choices.some(([v]) => v === value);
	if (option?.kind === "number")
		return (
			Number.isFinite(value) &&
			(value as number) >= option.min &&
			(value as number) <= option.max
		);
	return true;
}
export function loadPrefs(): Prefs {
	try {
		const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}");
		const known = Object.entries(defaults).filter(
			([k, v]) =>
				saved[k] !== null && typeof saved[k] === typeof v && fits(k, saved[k]),
		);
		const prefs = {
			...defaults,
			...Object.fromEntries(known.map(([k]) => [k, saved[k]])),
		};
		// Large text used to enlarge the code too, before the code had its own size.
		if (saved.text === "large" && saved.codeSize === undefined)
			prefs.codeSize = prefs.termSize = 15;
		return prefs;
	} catch {
		return defaults;
	}
}

/** The message a new conversation of this project starts with. */
export const starterOf = (p: Prefs, workspace = "") =>
	(p.starters[workspace] ?? p.starter).trim();

let now = defaults;
/** For the code that lives outside React: editor states, the terminal and Luma's eyes. */
export const current = () => now;
const light = matchMedia("(prefers-color-scheme: light)");
light.addEventListener("change", () => paint());

let extension: Colors | undefined;
const themeKeys = ["canvas", "surface", "panel", "accent"] as const;
function paint() {
	const root = document.documentElement;
	root.dataset.theme =
		extension?.base ??
		(now.theme === "system" ? (light.matches ? "light" : "dark") : now.theme);
}

/** Keep the original theme and accent intact for when the extension is turned off. */
export function setPalette(colors?: Colors) {
	if (extension === colors) return;
	extension = colors;
	paint();
	const css = document.documentElement.style;
	for (const key of themeKeys) {
		if (colors) css.setProperty(`--${key}`, colors[key]);
		else css.removeProperty(`--${key}`);
	}
	if (colors)
		css.setProperty(
			"--accent-hover",
			"color-mix(in srgb, var(--accent) 86%, var(--heading))",
		);
	else css.removeProperty("--accent-hover");
}

const fonts = {
	jetbrains: '"JetBrains Mono"',
	cascadia: '"Cascadia Code", "Cascadia Mono"',
	consolas: "Consolas",
};
export function applyPrefs(p: Prefs) {
	now = p;
	const root = document.documentElement;
	for (const key of [
		"accent",
		"density",
		"text",
		"round",
		"motion",
		"contrast",
		"icons",
		"glass",
		"float",
		"chatWidth",
	] as const)
		root.dataset[key] = String(p[key]);
	paint();
	const css = {
		"--code-size": `${p.codeSize}px`,
		"--code-font": `${fonts[p.codeFont]}, var(--mono)`,
		"--code-line": { tight: "1.45", normal: "1.68", loose: "1.95" }[p.codeLine],
		"--code-ligatures": p.ligatures ? "1" : "0",
	};
	for (const [name, value] of Object.entries(css))
		root.style.setProperty(name, value);
	localStorage.setItem(KEY, JSON.stringify(p));
}
