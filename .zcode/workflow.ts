
export type Phase = "implement" | "audit" | "unit-tests" | "device-test" | "vision" | "smoke";

export interface Area {
  name: string;
  phases: Phase[];
  status: Record<Phase, "not-started" | "done" | "blocked">;
}

export const workflow = {
  repo: "SuperNSH/logging",
  gates: [
    "cargo fmt --all -- --check",
    "cargo clippy --all-targets --all-features -- -D warnings",
    "cargo test --all-features --no-fail-fast",
  ],
  areas: [
    {
      name: "logging",
      phases: ["implement", "audit", "unit-tests", "device-test", "vision", "smoke"],
      status: {
        "implement": "done",
        "audit": "done",
        "unit-tests": "done",
        "device-test": "blocked",
        "vision": "blocked",
        "smoke": "done",
      },
    },
  ] satisfies Area[],
};
