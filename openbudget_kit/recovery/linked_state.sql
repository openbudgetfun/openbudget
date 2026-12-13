-- Additional synthetic source only. No corresponding target schema.
-- Test a completed read and a settled usage attempt with valid foreign keys.
ALTER TABLE recovery_copy.wallet_network_state
 ADD COLUMN "walletId" uuid NOT NULL REFERENCES recovery_copy.wallet(id) ON DELETE CASCADE,
 ADD COLUMN network text NOT NULL, ADD COLUMN "lastReadAt" timestamp,
 ADD COLUMN "lastError" text, ADD COLUMN "historyCursor" text,
 ADD COLUMN "updatedAt" timestamp NOT NULL, ADD UNIQUE ("walletId",network);
INSERT INTO recovery_copy.wallet_network_state
 SELECT gen_random_uuid(),id,network,"lastSyncedAt",NULL,'synthetic-cursor',"updatedAt"
 FROM recovery_copy.wallet;

ALTER TABLE recovery_copy.agent_usage_reservation
 ADD COLUMN "attemptId" uuid NOT NULL UNIQUE, ADD COLUMN "userId" uuid NOT NULL,
 ADD COLUMN purpose text NOT NULL, ADD COLUMN "periodStart" timestamp NOT NULL,
 ADD COLUMN "periodEnd" timestamp NOT NULL, ADD COLUMN "reservedMicroUsd" bigint NOT NULL,
 ADD COLUMN state text NOT NULL, ADD COLUMN "reservedAt" timestamp NOT NULL,
 ADD COLUMN "expiresAt" timestamp NOT NULL, ADD COLUMN "updatedAt" timestamp NOT NULL,
 ADD COLUMN "usageRecordId" uuid UNIQUE REFERENCES recovery_copy.agent_usage_record(id) ON DELETE SET NULL;
INSERT INTO recovery_copy.agent_usage_reservation
 SELECT gen_random_uuid(),gen_random_uuid(),"userId",'chat',"allowancePeriodStart","allowancePeriodEnd",
        1200,'settled',"createdAt"-interval '10 seconds',"createdAt"+interval '1 hour',"createdAt",id
 FROM recovery_copy.agent_usage_record WHERE provider='zen';
