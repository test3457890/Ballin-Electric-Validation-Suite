//! Read-only hardware inventory and repeatable acceptance report with explicit
//! provenance, units, unknown/unavailable states, and customer redaction.
//!
//! A generated acceptance report is never evidence that physical stress tests
//! passed: fixture data always forces `HoldFixtureOnly`, and incomplete or
//! unverified live inventories never auto-approve shipment release.

use crate::{Audience, ReportData};
use be_core::inventory::{Inventory, format_bytes};
use be_core::model::{DataQuality, Provenance};
use be_core::status::TestStatus;
use be_core::time::UtcMillis;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvidenceClass {
    FixtureSimulated,
    LiveReadOnlyInventory,
    StoredRun {
        run_id: i64,
        fixture: bool,
        run_state: String,
    },
}

impl EvidenceClass {
    pub fn banner(&self) -> &'static str {
        match self {
            Self::FixtureSimulated => "SIMULATED / FIXTURE DATA -- NOT PHYSICAL HARDWARE EVIDENCE",
            Self::LiveReadOnlyInventory => "READ-ONLY OS INVENTORY -- NO STRESS WORKLOADS EXECUTED",
            Self::StoredRun { fixture: true, .. } => {
                "STORED RUN (FIXTURE / SIMULATED) -- NOT VALID FOR RELEASE"
            }
            Self::StoredRun { fixture: false, .. } => {
                "STORED RUN (LIVE PROVENANCE) -- REQUIRES HUMAN RELEASE REVIEW"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldState {
    Measured,
    Observed,
    Unknown,
    Unavailable,
}

impl FieldState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Measured => "MEASURED",
            Self::Observed => "OBSERVED",
            Self::Unknown => "UNKNOWN",
            Self::Unavailable => "UNAVAILABLE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceptanceDisposition {
    HoldFixtureOnly,
    HoldIncompleteOrUnknown,
    PendingEngineeringReview,
}

impl AcceptanceDisposition {
    pub fn label(self) -> &'static str {
        match self {
            Self::HoldFixtureOnly => "HOLD (FIXTURE ONLY -- NOT PHYSICAL EVIDENCE)",
            Self::HoldIncompleteOrUnknown => {
                "HOLD (INCOMPLETE, FAILED, OR UNKNOWN FIELDS REQUIRE REVIEW)"
            }
            Self::PendingEngineeringReview => {
                "PENDING ENGINEERING REVIEW (NO AUTOMATIC RELEASE APPROVAL)"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceFieldRow {
    pub subsystem: String,
    pub field: String,
    pub value: Option<String>,
    pub unit: Option<String>,
    pub state: FieldState,
    pub provenance: String,
    pub note: Option<String>,
    #[serde(default)]
    pub sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcceptanceInventoryReport {
    pub schema: u32,
    pub generated_utc: UtcMillis,
    pub evidence_class: EvidenceClass,
    pub disposition: AcceptanceDisposition,
    pub stress_tests_executed: bool,
    pub rows: Vec<AcceptanceFieldRow>,
    pub limitations: Vec<String>,
}

fn push_opt(
    rows: &mut Vec<AcceptanceFieldRow>,
    subsystem: &str,
    field: impl Into<String>,
    value: Option<String>,
    unit: Option<&str>,
    provenance: &str,
    sensitive: bool,
) {
    let state = match &value {
        Some(_) => FieldState::Observed,
        None => FieldState::Unknown,
    };
    rows.push(AcceptanceFieldRow {
        subsystem: subsystem.into(),
        field: field.into(),
        value,
        unit: unit.map(str::to_string),
        state,
        provenance: provenance.into(),
        note: None,
        sensitive,
    });
}

fn append_inventory_rows(rows: &mut Vec<AcceptanceFieldRow>, inv: &Inventory, provenance: &str) {
    push_opt(
        rows,
        "system",
        "manufacturer",
        inv.system.manufacturer.clone(),
        None,
        provenance,
        false,
    );
    push_opt(
        rows,
        "system",
        "product",
        inv.system.product.clone(),
        None,
        provenance,
        false,
    );
    push_opt(
        rows,
        "system",
        "serial",
        inv.system.serial.clone(),
        None,
        provenance,
        true,
    );
    push_opt(
        rows,
        "system",
        "hostname",
        inv.system.hostname.clone(),
        None,
        provenance,
        true,
    );
    push_opt(
        rows,
        "os",
        "name",
        inv.os.name.clone(),
        None,
        provenance,
        false,
    );
    push_opt(
        rows,
        "os",
        "arch",
        Some(inv.os.arch.clone()),
        None,
        provenance,
        false,
    );

    if let Some(cpu) = &inv.cpu {
        push_opt(
            rows,
            "cpu",
            "model",
            cpu.model.clone(),
            None,
            provenance,
            false,
        );
        rows.push(AcceptanceFieldRow {
            subsystem: "cpu".into(),
            field: "logical_cpus".into(),
            value: Some(cpu.logical_cpus.to_string()),
            unit: Some("threads".into()),
            state: FieldState::Observed,
            provenance: provenance.into(),
            note: None,
            sensitive: false,
        });
        push_opt(
            rows,
            "cpu",
            "base_clock",
            cpu.base_mhz.map(|v| format!("{v:.1}")),
            Some("MHz"),
            provenance,
            false,
        );
        push_opt(
            rows,
            "cpu",
            "max_clock",
            cpu.max_mhz.map(|v| format!("{v:.1}")),
            Some("MHz"),
            provenance,
            false,
        );
    } else {
        rows.push(AcceptanceFieldRow {
            subsystem: "cpu".into(),
            field: "cpu_info".into(),
            value: None,
            unit: None,
            state: FieldState::Unknown,
            provenance: provenance.into(),
            note: Some("CPU descriptor not reported by provider".into()),
            sensitive: false,
        });
    }

    if let Some(mem) = &inv.memory {
        rows.push(AcceptanceFieldRow {
            subsystem: "memory".into(),
            field: "total_bytes".into(),
            value: Some(mem.total_bytes.to_string()),
            unit: Some("bytes".into()),
            state: FieldState::Observed,
            provenance: provenance.into(),
            note: Some(format_bytes(mem.total_bytes)),
            sensitive: false,
        });
        push_opt(
            rows,
            "memory",
            "available_bytes",
            mem.available_bytes.map(|b| b.to_string()),
            Some("bytes"),
            provenance,
            false,
        );
    } else {
        rows.push(AcceptanceFieldRow {
            subsystem: "memory".into(),
            field: "memory_info".into(),
            value: None,
            unit: Some("bytes".into()),
            state: FieldState::Unknown,
            provenance: provenance.into(),
            note: Some("Memory info not reported by provider".into()),
            sensitive: false,
        });
    }

    for disk in &inv.storage {
        push_opt(
            rows,
            "storage",
            format!("{}:size", disk.name),
            disk.size_bytes.map(|b| b.to_string()),
            Some("bytes"),
            provenance,
            false,
        );
        push_opt(
            rows,
            "storage",
            format!("{}:serial", disk.name),
            disk.serial.clone(),
            None,
            provenance,
            true,
        );
    }

    for dev in &inv.pci {
        push_opt(
            rows,
            "pci",
            format!("{}:link_width", dev.address),
            dev.current_link_width.map(|w| format!("x{w}")),
            Some("lanes"),
            provenance,
            false,
        );
    }

    for gpu in &inv.gpus {
        push_opt(
            rows,
            "gpu",
            format!("{}:vram_total", gpu.id),
            gpu.vram_total_bytes.map(|b| b.to_string()),
            Some("bytes"),
            gpu.telemetry_source.as_deref().unwrap_or(provenance),
            false,
        );
    }

    for net in &inv.network {
        push_opt(
            rows,
            "network",
            format!("{}:mac", net.name),
            net.mac.clone(),
            None,
            provenance,
            true,
        );
    }

    for sensor in &inv.sensors {
        let state = if sensor.value.is_some() {
            FieldState::Measured
        } else {
            FieldState::Unknown
        };
        rows.push(AcceptanceFieldRow {
            subsystem: "sensors".into(),
            field: sensor.id.clone(),
            value: sensor.value.map(|v| format!("{v:.2}")),
            unit: if sensor.unit.is_empty() {
                None
            } else {
                Some(sensor.unit.clone())
            },
            state,
            provenance: sensor.source.clone(),
            note: Some(format!("{} {}", sensor.chip, sensor.label)),
            sensitive: false,
        });
    }

    for u in &inv.unavailable {
        rows.push(AcceptanceFieldRow {
            subsystem: "unavailable".into(),
            field: u.item.clone(),
            value: None,
            unit: None,
            state: FieldState::Unavailable,
            provenance: provenance.into(),
            note: Some(u.reason.clone()),
            sensitive: false,
        });
    }
}

impl AcceptanceInventoryReport {
    pub fn from_inventory(inv: &Inventory, fixture: bool) -> Self {
        let evidence_class = if fixture {
            EvidenceClass::FixtureSimulated
        } else {
            EvidenceClass::LiveReadOnlyInventory
        };
        let prov = if fixture {
            "fixture:synthetic-inventory"
        } else {
            &inv.provider
        };
        let mut rows = Vec::new();
        append_inventory_rows(&mut rows, inv, prov);

        let has_unknown_or_unavail = rows
            .iter()
            .any(|r| matches!(r.state, FieldState::Unknown | FieldState::Unavailable));
        let disposition = if fixture {
            AcceptanceDisposition::HoldFixtureOnly
        } else if has_unknown_or_unavail || inv.sensors.is_empty() {
            AcceptanceDisposition::HoldIncompleteOrUnknown
        } else {
            AcceptanceDisposition::PendingEngineeringReview
        };

        Self {
            schema: 1,
            generated_utc: UtcMillis::now(),
            evidence_class,
            disposition,
            stress_tests_executed: false,
            rows,
            limitations: vec![
                "Read-only inventory snapshot only; no automatic stress workloads were executed."
                    .into(),
                "Fixture outputs never count as physical-hardware validation evidence.".into(),
                "Shipment approval requires approved device profiles and human engineering sign-off."
                    .into(),
            ],
        }
    }

    pub fn from_report_data(data: &ReportData) -> Self {
        let is_fixture = data.run.fixture
            || data
                .results
                .iter()
                .any(|(_, r)| r.provenance == Provenance::Fixture);
        let mut rows = Vec::new();
        if let Some(inv) = &data.inventory {
            let prov = if is_fixture {
                "fixture:stored-run-inventory"
            } else {
                &inv.provider
            };
            append_inventory_rows(&mut rows, inv, prov);
        }

        let mut any_not_pass = false;
        for (step, res) in &data.results {
            if res.status != TestStatus::Pass {
                any_not_pass = true;
            }
            let step_prov = match res.provenance {
                Provenance::Live => "live:test-run",
                Provenance::Fixture => "fixture:test-run",
            };
            if res.measurements.is_empty() {
                rows.push(AcceptanceFieldRow {
                    subsystem: "test".into(),
                    field: format!("{step}:{}", res.test_id),
                    value: Some(format!("{:?}", res.status)),
                    unit: None,
                    state: FieldState::Observed,
                    provenance: step_prov.into(),
                    note: None,
                    sensitive: false,
                });
            }
            for m in &res.measurements {
                let state = match (m.quality, &m.value, &m.text) {
                    (DataQuality::Unavailable, _, _) => FieldState::Unavailable,
                    (_, Some(_), _) | (_, _, Some(_)) => FieldState::Measured,
                    _ => FieldState::Unknown,
                };
                let value = m
                    .value
                    .map(|v| format!("{v:.3}"))
                    .or_else(|| m.text.clone());
                rows.push(AcceptanceFieldRow {
                    subsystem: "test".into(),
                    field: format!("{step}:{}:{}", res.test_id, m.name),
                    value,
                    unit: if m.unit.is_empty() {
                        None
                    } else {
                        Some(m.unit.clone())
                    },
                    state,
                    provenance: step_prov.into(),
                    note: None,
                    sensitive: false,
                });
            }
        }

        let has_unknown = rows
            .iter()
            .any(|r| matches!(r.state, FieldState::Unknown | FieldState::Unavailable));
        let disposition = if is_fixture {
            AcceptanceDisposition::HoldFixtureOnly
        } else if data.run.state != "completed" || any_not_pass || has_unknown {
            AcceptanceDisposition::HoldIncompleteOrUnknown
        } else {
            AcceptanceDisposition::PendingEngineeringReview
        };

        Self {
            schema: 1,
            generated_utc: UtcMillis::now(),
            evidence_class: EvidenceClass::StoredRun {
                run_id: data.run.id,
                fixture: is_fixture,
                run_state: data.run.state.clone(),
            },
            disposition,
            stress_tests_executed: false,
            rows,
            limitations: vec![
                "A generated report is never by itself proof of hardware readiness.".into(),
                "Fixture-provenance records always force HOLD disposition.".into(),
            ],
        }
    }

    /// Deterministic synthetic fixture inventory for repeatable CI and operator review.
    pub fn fixture_demo() -> Self {
        use be_core::inventory::{CpuInfo, MemoryInfo, SensorKind, SensorReading, StorageDevice};
        let mut inv = Inventory {
            platform: "fixture-linux".into(),
            provider: "fixture-demo".into(),
            ..Default::default()
        };
        inv.system.manufacturer = Some("Ballin Electric (Fixture)".into());
        inv.system.product = Some("BE-01-SYNTHETIC".into());
        inv.system.serial = Some("FIXTURE-SER-0001".into());
        inv.system.hostname = Some("fixture-bench-01".into());
        inv.os.name = Some("Synthetic Linux".into());
        inv.os.arch = "x86_64".into();
        inv.cpu = Some(CpuInfo {
            model: Some("Synthetic CPU".into()),
            logical_cpus: 8,
            base_mhz: Some(3200.0),
            max_mhz: None,
            ..Default::default()
        });
        inv.memory = Some(MemoryInfo {
            total_bytes: 32 * 1024 * 1024 * 1024,
            available_bytes: Some(24 * 1024 * 1024 * 1024),
            ..Default::default()
        });
        inv.storage.push(StorageDevice {
            name: "nvme0n1".into(),
            serial: Some("FIXTURE-NVME-99".into()),
            size_bytes: Some(1_000_000_000_000),
            ..Default::default()
        });
        inv.sensors.push(SensorReading {
            id: "fixture:cpu:temp1".into(),
            chip: "fixture-coretemp".into(),
            label: "Package".into(),
            kind: SensorKind::Temperature,
            value: Some(41.5),
            unit: "°C".into(),
            crit: None,
            max: None,
            ts: UtcMillis::now(),
            source: "fixture:synthetic-sensor".into(),
        });
        inv.note_unavailable(
            "SMART/NVMe health",
            "Synthetic fixture only; physical smartctl not executed",
        );
        Self::from_inventory(&inv, true)
    }

    pub fn redacted_rows(&self, audience: Audience) -> Vec<AcceptanceFieldRow> {
        self.rows
            .iter()
            .filter(|r| audience == Audience::Internal || !r.sensitive)
            .cloned()
            .collect()
    }

    pub fn to_json(&self, audience: Audience) -> String {
        let mut copy = self.clone();
        copy.rows = self.redacted_rows(audience);
        serde_json::to_string_pretty(&copy).unwrap_or_default()
    }

    pub fn to_markdown(&self, audience: Audience) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Read-Only Inventory Acceptance Report");
        let _ = writeln!(out);
        let _ = writeln!(out, "> {}", self.evidence_class.banner());
        let _ = writeln!(out);
        let _ = writeln!(out, "- Disposition: `{}`", self.disposition.label());
        let _ = writeln!(
            out,
            "- Stress tests executed: `{}`",
            self.stress_tests_executed
        );
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "| Subsystem | Field | Value | Unit | State | Provenance | Note |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- | --- |");
        for row in self.redacted_rows(audience) {
            let val = row.value.as_deref().unwrap_or("-");
            let unit = row.unit.as_deref().unwrap_or("-");
            let note = row.note.as_deref().unwrap_or("-");
            let _ = writeln!(
                out,
                "| `{}` | `{}` | {} | {} | `{}` | `{}` | {} |",
                row.subsystem,
                row.field,
                val.replace('|', "\\|"),
                unit.replace('|', "\\|"),
                row.state.label(),
                row.provenance,
                note.replace('|', "\\|"),
            );
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "## Limitations");
        let _ = writeln!(out);
        for lim in &self.limitations {
            let _ = writeln!(out, "- {lim}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_demo_forces_hold_and_preserves_units_and_unknowns() {
        let report = AcceptanceInventoryReport::fixture_demo();
        assert_eq!(report.disposition, AcceptanceDisposition::HoldFixtureOnly);
        assert!(!report.stress_tests_executed);
        assert!(
            report
                .rows
                .iter()
                .any(|r| r.field == "max_clock" && r.state == FieldState::Unknown)
        );
        assert!(
            report
                .rows
                .iter()
                .any(|r| r.field == "SMART/NVMe health" && r.state == FieldState::Unavailable)
        );
        assert!(
            report
                .rows
                .iter()
                .any(|r| r.field == "fixture:cpu:temp1" && r.unit.as_deref() == Some("°C"))
        );
    }

    #[test]
    fn customer_audience_redacts_serials_and_hostnames() {
        let report = AcceptanceInventoryReport::fixture_demo();
        let internal_json = report.to_json(Audience::Internal);
        assert!(internal_json.contains("FIXTURE-SER-0001"));
        assert!(internal_json.contains("fixture-bench-01"));

        let cust_json = report.to_json(Audience::Customer);
        assert!(!cust_json.contains("FIXTURE-SER-0001"));
        assert!(!cust_json.contains("FIXTURE-NVME-99"));
        assert!(!cust_json.contains("fixture-bench-01"));

        let cust_md = report.to_markdown(Audience::Customer);
        assert!(!cust_md.contains("FIXTURE-SER-0001"));
        assert!(cust_md.contains("HOLD (FIXTURE ONLY"));
    }

    #[test]
    fn live_inventory_with_unavailable_sensors_holds_for_review() {
        let mut inv = Inventory {
            platform: "linux".into(),
            provider: "linux".into(),
            ..Default::default()
        };
        inv.os.arch = "x86_64".into();
        let report = AcceptanceInventoryReport::from_inventory(&inv, false);
        assert_eq!(
            report.disposition,
            AcceptanceDisposition::HoldIncompleteOrUnknown
        );
    }
}
