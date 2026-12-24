import type { Transaction } from "@codemirror/state";
import type { Cursor, Edit, Handoff } from "./api";

const ansi = new RegExp(`${String.fromCharCode(27)}\\[[0-?]*[ -/]*[@-~]`, "g");
type Listener = (epoch: number, path: string) => void;

// Keep private buffers on the editor side. The native path checks are authoritative.
export function projectSource(path: string) {
	return !/(?:^|\/)(?:\.env(?:\.[^/]*)?|\.git|\.covalos|\.npmrc|\.netrc|\.ssh|\.aws|\.credentials|\.git-credentials|credentials\.json|id_(?:rsa|ed25519)[^/]*|[^/]*\.(?:pem|key|p12|pfx))(?:\/|$)/i.test(
		path,
	);
}

class Signals {
	private epoch = -1;
	private recent: Edit[] = [];
	private error: string | null = null;
	private partial = "";
	private listeners = new Set<Listener>();

	private enter(epoch: number) {
		if (epoch <= this.epoch) return epoch === this.epoch;
		this.epoch = epoch;
		this.recent = [];
		this.clearTerminal(epoch);
		return true;
	}
	subscribe(listener: Listener) {
		this.listeners.add(listener);
		return () => {
			this.listeners.delete(listener);
		};
	}
	/** O(changed ranges). No full-document copy on a keystroke. */
	edit(epoch: number, path: string, transaction: Transaction) {
		if (!this.enter(epoch) || !transaction.docChanged || !projectSource(path))
			return;
		transaction.changes.iterChangedRanges((_from, _to, start, end) => {
			const firstLine = transaction.newDoc.lineAt(start).number;
			const lastLine = transaction.newDoc.lineAt(end).number;
			const last = this.recent[0];
			if (last?.path === path && last.firstLine === firstLine) {
				this.recent[0] = { path, firstLine, lastLine };
			} else {
				this.recent.unshift({ path, firstLine, lastLine });
				this.recent.length = Math.min(this.recent.length, 8);
			}
		});
		for (const listener of this.listeners) listener(epoch, path);
	}
	clearTerminal(epoch: number) {
		if (epoch !== this.epoch) return;
		this.error = null;
		this.partial = "";
	}
	/** Keep a bounded partial line for split ANSI/PTY chunks. Starting a new
	 * command invalidates the preceding error even if it emits no output. */
	terminal(epoch: number, chunk: string) {
		if (!this.enter(epoch)) return;
		const lines = (this.partial + chunk.slice(-8192)).split(/\r\n?|\n/);
		this.partial = (lines.at(-1) ?? "").slice(-1024);
		for (const raw of lines) {
			const line = raw.replace(ansi, "").trim();
			if (
				!/\b(?:\w*error|err_\w+|failed|fatal|panic|exception)\b/i.test(line) ||
				/\b0 (?:errors?|failed)\b/i.test(line)
			)
				continue;
			this.error = line.length <= 512 && !sensitive(line) ? line : null;
		}
	}
	freeze(epoch: number, intention: string, cursor: Cursor | null): Handoff {
		if (!this.enter(epoch)) throw new Error("stale");
		return Object.freeze({
			intention: intention.trim(),
			cursor:
				cursor && projectSource(cursor.path) && !sensitive(cursor.path)
					? Object.freeze({ ...cursor })
					: null,
			recent: Object.freeze(
				this.recent
					.filter((e) => !sensitive(e.path))
					.map((e) => Object.freeze({ ...e })),
			),
			terminalError: this.error,
		});
	}
}

function sensitive(s: string) {
	return (
		/(?:\.env|\.npmrc|\.netrc|\.pem\b|\.key\b|\.pfx\b|\.p12\b|\.ssh\b|\.aws\b|\.covalos\b|\.credentials|credentials\.json|\.git-credentials|id_rsa|id_ed25519|authorization|bearer |password|passwd|private key|(?:api[_-]?key|token|secret)\s*[:=]|cookie:|sk-ant-|sk-proj-|ghp_|github_pat_|xoxb-|akia|:\/\/[^/]*@)/i.test(
			s,
		) || Array.from(s).some((c) => c.charCodeAt(0) < 32)
	);
}
export const signals = new Signals();
