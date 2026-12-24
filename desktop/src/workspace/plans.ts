import type { EnterpriseContract } from "./enterprise";

export type Plan = "core" | "plus" | "pro" | "enterprise";
export type LocalFeature =
	| "editor"
	| "byok"
	| "multiCli"
	| "workspaceCommands"
	| "isolatedTasks"
	| "inbox"
	| "handoff"
	| "graveyard"
	| "blastRadius"
	| "shadow"
	| "arena";

type Capability = { since: Plan; included: boolean } & (
	| { key: LocalFeature; availability: "local"; enabled: boolean }
	| {
			key: keyof EnterpriseContract;
			availability: "standardContract" | "experimentalContract";
			enabled: false;
	  }
);
export type Catalog = { plan: Plan; features: readonly Capability[] };

/** Small UI projection. The Rust handler independently checks every privileged operation. */
export function enabled(catalog: Catalog, key: LocalFeature) {
	return (
		key === "editor" ||
		key === "byok" ||
		catalog.features.some(
			(feature) =>
				feature.availability === "local" &&
				feature.key === key &&
				feature.enabled &&
				feature.included,
		)
	);
}
