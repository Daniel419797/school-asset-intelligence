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

export type ConstellationNode = {
  id: string;
  node_kind: "registered_asset";
  asset_code: string;
  name: string;
  category: string;
  condition: AssetCondition;
  lifecycle: AssetLifecycle;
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
