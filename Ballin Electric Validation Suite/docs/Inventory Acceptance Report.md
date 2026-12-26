# Read-Only Inventory and Repeatable Acceptance Report

`be_reporting::acceptance` and `bevalidate acceptance-report` provide a traceable, read-only snapshot of hardware inventory and optional stored-run measurements with explicit units, provenance, and `UNKNOWN` / `UNAVAILABLE` states.

- **No stress workloads executed:** Reading OS inventory never triggers CPU/RAM/GPU stress or burn-in profiles.
- **Fixture separation:** Any simulated or fixture-provenance input forces `HOLD (FIXTURE ONLY -- NOT PHYSICAL EVIDENCE)`.
- **Conservative disposition:** Missing, failed, unknown, or unavailable sensor/hardware fields force `HOLD (INCOMPLETE, FAILED, OR UNKNOWN FIELDS REQUIRE REVIEW)`; complete live runs still return `PENDING ENGINEERING REVIEW` rather than auto-approving shipment.
- **Customer redaction:** `--audience customer` (or global `--customer`) omits sensitive system serials, hostnames, storage serials, and network MAC addresses in both JSON and Markdown.

## CLI Usage

Deterministic synthetic fixture demo (safe in CI and offline review):

```bash
bevalidate acceptance-report --fixture-demo --format json
bevalidate acceptance-report --fixture-demo --format text
```

Read-only snapshot of the current host (no stress workloads):

```bash
bevalidate acceptance-report --format text --audience customer
```

From a stored run in SQLite:

```bash
bevalidate --db path/to/cli.db acceptance-report --run-id 1 --format text --out acceptance.md
```
