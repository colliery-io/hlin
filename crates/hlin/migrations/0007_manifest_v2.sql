-- The manifest loses the data form (decision HLIN-A-0017, task HLIN-T-0126).
--
-- 1. The contract hash has a version. The canonical form changed: a panel no
--    longer carries `envelope` and `data`. A row written before this has hash
--    version 1. The registry does not judge a change against a hash of
--    another version: it takes the new hash as the baseline, and raises no
--    violation for that poll.
ALTER TABLE platforms
    ADD COLUMN contract_hash_version INTEGER NOT NULL DEFAULT 1;

-- 2. A layout keeps no chosen kind and no thresholds. The panel items drop
--    `kind_override` and `customizations`. The shell ignores them when it
--    reads an item; this only stops old rows from carrying them.
UPDATE layouts
SET items = (
    SELECT COALESCE(
        jsonb_agg(
            CASE WHEN item ->> 'type' = 'panel'
                 THEN item - 'kind_override' - 'customizations'
                 ELSE item
            END
            ORDER BY position
        ),
        '[]'::jsonb
    )
    FROM jsonb_array_elements(items) WITH ORDINALITY AS listed (item, position)
)
WHERE jsonb_typeof(items) = 'array'
  AND EXISTS (
      SELECT 1 FROM jsonb_array_elements(items) AS listed (item)
      WHERE item ? 'kind_override' OR item ? 'customizations'
  );

-- 3. The table that had a `kind_override` column was dropped in 0005. If a
--    database still has it, the column goes.
ALTER TABLE IF EXISTS panel_instances DROP COLUMN IF EXISTS kind_override;
ALTER TABLE IF EXISTS panel_instances DROP COLUMN IF EXISTS customizations;
