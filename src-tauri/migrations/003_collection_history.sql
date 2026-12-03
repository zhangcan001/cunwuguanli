-- Historical and active collection rows use the same balance calculation.
DROP VIEW collection_balances;
CREATE VIEW collection_balances AS
SELECT id, project_id, subject_type, resident_id, household_id, due_cents, paid_cents,
       max(due_cents - paid_cents, 0) AS unpaid_cents,
       CASE WHEN paid_cents >= due_cents THEN 'paid'
            WHEN paid_cents = 0 THEN 'unpaid' ELSE 'partial' END AS payment_status
FROM collection_records;
