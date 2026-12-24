import type { Prefs } from "../prefs";
import type { Check, Decision } from "./api";

/** Wire contracts only. No tenant, identity provider or cloud service is assumed. */
export type EnterpriseFeature = keyof EnterpriseContract;

type Scope = Readonly<{
	version: 1;
	organizationId: string;
	repositoryId: string;
	revision: string;
}>;
type Evidence = Readonly<{
	eventId: string;
	actorId: string;
	at: string;
	turnId?: string;
}>;
type DocumentRange = Readonly<{
	path: string;
	blob: string;
	firstLine: number;
	lastLine: number;
}>;

export type ProvenanceStrip = Scope & {
	ranges: readonly (DocumentRange &
		(
			| { source: "unknown" }
			| (Evidence & { source: "human" })
			| (Evidence & {
					source: "ai" | "mixed";
					model: string;
					turnId: string;
					reviewedBy?: string;
			  })
		))[];
};

export type OrgLease = Scope & {
	policyId: string;
	expiresAt: string;
	allowedPaths: readonly string[];
	deniedPaths: readonly string[];
	checks: readonly Check[];
	maxFiles: number;
	maxRuns: number;
	maxBytes: number;
	requiredReviewers: readonly string[];
};

export type CausalGraph = Scope & {
	events: readonly (Evidence & {
		kind: "turn" | "approval" | "edit" | "verification" | "rollback";
		parentIds: readonly string[];
		target?: DocumentRange;
	})[];
};

export type PolicyDryRun = Scope & {
	candidate: OrgLease;
	basePolicyId: string;
	observations: readonly {
		eventId: string;
		current: "allow" | "deny" | "review";
		proposed: "allow" | "deny" | "review";
		reasonCode: string;
	}[];
	// Simulations cannot be exchanged for permissions.
	effect: "reportOnly";
};

type Right = "read" | "review" | "publish" | "managePolicy" | "viewAudit";
export type IdentityAudit = Scope & {
	identity: {
		issuer: string;
		subject: string;
		protocol: "oidc" | "saml";
		expiresAt: string;
	};
	roles: readonly { roleId: string; grants: readonly Right[] }[];
	audit: readonly (Evidence & {
		sequence: number;
		action: Right;
		resourceId: string;
		outcome: "allowed" | "denied";
		policyId: string;
	})[];
};

// The allowlist excludes accounts, API keys, executable paths and permissions.
type Portable = Pick<
	Prefs,
	"theme" | "density" | "text" | "codeSize" | "termSize"
>;
type Preference = {
	[K in keyof Portable]: {
		collection: "preferences";
		key: K;
		value: Portable[K];
	};
}[keyof Portable];

export type PrivateMarketplaceSync = Scope & {
	packages: readonly {
		id: string;
		version: string;
		kind: "theme" | "skill" | "plugin";
		digest: string;
		signerId: string;
		permissions: readonly Right[];
	}[];
	changes: readonly ({
		baseRevision: string;
		conflict: "requireReview";
	} & (Preference | { collection: "graveyard"; decision: Decision }))[];
};

/** Each catalog id has exactly one payload. */
export type EnterpriseContract = {
	lineProvenance: ProvenanceStrip;
	orgLeases: OrgLease;
	causalGraph: CausalGraph;
	policyDryRun: PolicyDryRun;
	identityAudit: IdentityAudit;
	privateMarketplaceSync: PrivateMarketplaceSync;
};
