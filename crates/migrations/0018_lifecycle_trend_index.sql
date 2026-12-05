-- Keep lifecycle trend aggregation efficient as the asset history grows.
CREATE INDEX inventory_asset_history_lifecycle_time_idx
    ON inventory_asset_history (recorded_at DESC)
    WHERE action = 'asset.lifecycle_changed';
