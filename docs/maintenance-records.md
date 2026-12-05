# Asset maintenance and repair records

## Data model

Migration `0015_asset_maintenance_records.sql` adds immutable maintenance records linked to canonical assets. Each record captures:

- Work type: inspection, preventive maintenance, repair, replacement, or other.
- Description of the fault, inspection, work performed, or part replaced.
- Optional technician/performer and vendor/service-centre names.
- Optional cost stored as integer minor currency units (for NGN, kobo) and a three-letter currency code.
- Date/time the work occurred, the staff member who recorded it, and server recording time.

Database triggers reject updates and deletes. If a record is inaccurate, staff must add a new record explaining the correction; the original evidence remains intact.

## Access and API

All endpoints require an authenticated staff session:

- `GET /api/v1/inventory/assets/{asset_id}/maintenance` — read maintenance history.
- `POST /api/v1/inventory/assets/{asset_id}/maintenance` — record completed work or an inspection.

Administrators, inventory managers, and technicians may create records. Viewers may read them. The API validates work type, description, optional names, non-negative cost, and currency code.

The Next.js dashboard exposes the same operations in the asset detail panel. Cost is entered in NGN and converted to integer kobo before submission.

## Relationship to asset lifecycle

Maintenance history is an evidence log, not a replacement for lifecycle state. Staff should separately update the asset lifecycle to `in_repair` when it enters repair and back to `active` when it returns to service. The maintenance record captures what happened; the lifecycle describes the asset's current operational state.
