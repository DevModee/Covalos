import type { Check } from "./api";

/** Transport-independent. An authenticated device supplies its short-lived
 * credential out of band. No account token or provider input is a wire field. */
export type CompanionRequest = {
	version: 1;
	sequence: number;
	turn: string;
	action:
		| { kind: "status" }
		| { kind: "permission"; ticket: string; allow: boolean }
		| { kind: "reply"; ticket: string; text: string };
};
export type CompanionView = {
	turn: string;
	status: "running" | "waiting" | "done" | "failed" | "stopped";
	pending: null | {
		ticket: string;
		question:
			| { kind: "read" | "edit"; path: string }
			| { kind: "verify"; check: Check }
			| { kind: "reply"; question: string };
	};
};
