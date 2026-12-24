import { tr } from "../i18n";
import type { Task } from "../ipc";

export const textOnly = (provider: string) =>
	provider === "opencode" || provider === "terminal";

/** Preserve the previous provider's preferences across text-only turns. */
export function forTransport(task: Task): Task {
	if (textOnly(task.provider) && task.images?.length) {
		throw new Error(
			tr(
				"Este CLI solo admite texto. Quitá las imágenes o elegí Claude Code o Codex.",
			),
		);
	}
	return textOnly(task.provider)
		? {
				...task,
				edits: task.edits && task.approve === true,
				model: null,
				effort: null,
				budget: null,
			}
		: task;
}
