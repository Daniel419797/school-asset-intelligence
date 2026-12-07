export type StaffRole = "administrator" | "inventory_manager" | "technician" | "viewer";

export type Staff = {
  id: string;
  email: string;
  display_name: string;
  role: StaffRole;
};

export type AssetCondition = "good" | "fair" | "poor" | "damaged";
export type AssetLifecycle = "active" | "in_repair" | "retired";

export type Asset = {
  id: string;
  asset_code: string;
  name: string;
  category: string;
  manufacturer: string | null;
  model: string | null;
  department: string;
  location: string;
  condition: AssetCondition;
  lifecycle: AssetLifecycle;
  created_at: string;
  updated_at: string;
};

export type AssetHistory = {
  id: string;
  asset_id: string;
  actor_kind: string;
  actor_id: string | null;
  action: string;
  reason: string;
  previous_state: unknown;
  new_state: unknown;
  recorded_at: string;
};

export type AssetMaintenanceRecord = {
  id: string;
  asset_id: string;
  maintenance_type: "inspection" | "preventive" | "repair" | "replacement" | "other";
  description: string;
  performed_by: string | null;
  vendor: string | null;
  cost_minor_units: number | null;
  currency: string;
  occurred_at: string;
  recorded_by_staff_id: string;
  recorded_at: string;
};

export type ConstellationNode = {
  id: string;
  node_kind: "registered_asset" | "discovered_candidate";
  asset_code: string | null;
  name: string;
  /** Hostname reported by the linked scanner observation, when one exists. */
  hostname?: string | null;
  category: string;
  condition: AssetCondition | null;
  lifecycle: AssetLifecycle | null;
  manufacturer: string | null;
  model: string | null;
  os_name: string | null;
  os_version: string | null;
  cpu_name: string | null;
  memory_bytes: number | null;
  storage_bytes: number | null;
  source_agent_id: string | null;
  discovery_state: "new" | "online" | "stale" | "missing" | "never_seen" | "revoked" | null;
  last_seen_at: string | null;
  last_updated_at: string;
};

export type ConstellationGroup = {
  department: string;
  location: string;
  nodes: ConstellationNode[];
};

export type ConstellationSnapshot = {
  generated_at_unix_ms: number;
  total_assets: number;
  registered_assets: number;
  discovered_candidates: number;
  missing_devices: number;
  stale_devices: number;
  groups: ConstellationGroup[];
};

export type StaffUser = {
  id: string;
  email: string;
  display_name: string;
  role: StaffRole;
  active: boolean;
  created_at: string;
  updated_at: string;
};

export type StaffAdminEvent = {
  id: string;
  actor_staff_id: string;
  target_staff_id: string;
  action: string;
  reason: string;
  previous_state: unknown;
  new_state: unknown;
  recorded_at: string;
};

export type DiscoveryAgent = {
  id: string;
  name: string;
  department: string;
  location: string;
  enrolled_by: string;
  enrollment_reason: string;
  agent_version: string | null;
  created_at: string;
  last_seen_at: string | null;
  revoked_at: string | null;
  revoked_by: string | null;
  revocation_reason: string | null;
};

export type AuditFinding = {
  id: string;
  finding_type: string;
  severity: "high" | "medium" | "low";
  title: string;
  description: string;
  asset_id: string | null;
  asset_code: string | null;
  agent_ids: string[];
  hostname: string | null;
  detected_at: string;
};

export type AuditSummary = {
  generated_at: string;
  total_findings: number;
  high: number;
  medium: number;
  low: number;
  findings: AuditFinding[];
};


export type AuditRunSummary = {
  id: string;
  generated_at: string;
  total_findings: number;
  high_findings: number;
  medium_findings: number;
  low_findings: number;
  created_at: string;
};

export type AuditRunDetail = {
  run: AuditRunSummary;
  findings: AuditFinding[];
};

export type AuditFindingWorkflow = {
  finding_key: string;
  status: "open" | "acknowledged" | "resolved";
  updated_by_staff_id: string;
  updated_at: string;
  latest_reason: string;
};

export type AuditFindingEvent = {
  id: string;
  finding_key: string;
  actor_staff_id: string;
  action: "acknowledged" | "resolved" | "reopened";
  reason: string;
  recorded_at: string;
};

export type DuplicateInvestigation = {
  finding_key: string;
  classification: "same_physical_device" | "distinct_devices" | "false_positive" | "physical_inspection_required";
  status: "reviewed" | "follow_up_required";
  reviewed_by_staff_id: string;
  reviewed_at: string;
  reason: string;
  follow_up_at: string | null;
};

export type DuplicateInvestigationEvent = {
  id: string;
  finding_key: string;
  actor_staff_id: string;
  classification: DuplicateInvestigation["classification"];
  status: DuplicateInvestigation["status"];
  reason: string;
  follow_up_at: string | null;
  recorded_at: string;
};

export type DuplicateCandidateEvidence = {
  agent_id: string;
  agent_name: string;
  department: string;
  location: string;
  enrolled_at: string;
  last_seen_at: string | null;
  observed_at: string | null;
  hostname: string | null;
  manufacturer: string | null;
  model: string | null;
  os_name: string | null;
  os_version: string | null;
  cpu_name: string | null;
  memory_bytes: number | null;
  storage_bytes: number | null;
  linked_asset_id: string | null;
  linked_asset_code: string | null;
  linked_asset_name: string | null;
};

export type AuditFindingException = {
  finding_key: string;
  status: "active" | "revoked";
  reason: string;
  created_by_staff_id: string;
  updated_by_staff_id: string;
  created_at: string;
  updated_at: string;
  expires_at: string;
  revoked_at: string | null;
  is_active: boolean;
};

export type AuditFindingExceptionEvent = {
  id: string;
  finding_key: string;
  actor_staff_id: string;
  action: "created" | "renewed" | "revoked";
  reason: string;
  expires_at: string | null;
  recorded_at: string;
};


export type ScanBatchSummary = {
  id: string;
  name: string;
  reason: string;
  status: "queued" | "running" | "completed" | "partial";
  expected_agents: number;
  completed_agents: number;
  failed_agents: number;
  created_by: string;
  created_at: string;
  completed_at: string | null;
};

export type ScanBatchJob = {
  id: string;
  batch_id: string;
  agent_id: string;
  status: "queued" | "leased" | "completed" | "failed";
  attempts: number;
  lease_expires_at: string | null;
  scan_run_id: string | null;
};

export type ScanRunSummary = {
  id: string;
  agent_id: string;
  agent_name: string;
  department: string;
  location: string;
  status: "running" | "completed" | "partial" | "failed";
  started_at: string;
  completed_at: string | null;
  accepted_count: number;
  duplicate_count: number;
  rejected_count: number;
};

export type DeviceObservation = {
  id: string;
  agent_id: string;
  scan_run_id: string;
  idempotency_key: string;
  observed_at: string;
  hostname: string;
  manufacturer: string | null;
  model: string | null;
  os_name: string | null;
  os_version: string | null;
  cpu_name: string | null;
  memory_bytes: number;
  storage_bytes: number;
  received_at: string;
};
