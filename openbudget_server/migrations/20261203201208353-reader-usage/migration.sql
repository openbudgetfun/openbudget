BEGIN;

--
-- Function: gen_random_uuid_v7()
-- Source: https://gist.github.com/kjmph/5bd772b2c2df145aa645b837da7eca74
-- License: MIT (copyright notice included on the generator source code).
--
create or replace function gen_random_uuid_v7()
returns uuid
as $$
begin
  -- use random v4 uuid as starting point (which has the same variant we need)
  -- then overlay timestamp
  -- then set version 7 by flipping the 2 and 1 bit in the version 4 string
  return encode(
    set_bit(
      set_bit(
        overlay(uuid_send(gen_random_uuid())
                placing substring(int8send(floor(extract(epoch from clock_timestamp()) * 1000)::bigint) from 3)
                from 1 for 6
        ),
        52, 1
      ),
      53, 1
    ),
    'hex')::uuid;
end
$$
language plpgsql
volatile;

--
-- ACTION ALTER TABLE
--
ALTER TABLE "agent_usage_record" ADD COLUMN "allowancePeriodStart" timestamp without time zone;
ALTER TABLE "agent_usage_record" ADD COLUMN "allowancePeriodEnd" timestamp without time zone;
CREATE INDEX "agent_usage_user_period_end_idx" ON "agent_usage_record" USING btree ("userId", "allowancePeriodEnd");
--
-- ACTION CREATE TABLE
--
CREATE TABLE "agent_usage_reservation" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "attemptId" uuid NOT NULL,
    "userId" uuid NOT NULL,
    "purpose" text NOT NULL,
    "periodStart" timestamp without time zone NOT NULL,
    "periodEnd" timestamp without time zone NOT NULL,
    "reservedMicroUsd" bigint NOT NULL,
    "state" text NOT NULL,
    "reservedAt" timestamp without time zone NOT NULL,
    "expiresAt" timestamp without time zone NOT NULL,
    "updatedAt" timestamp without time zone NOT NULL,
    "usageRecordId" uuid
);

-- Indexes
CREATE UNIQUE INDEX "agent_usage_reservation_attempt_idx" ON "agent_usage_reservation" USING btree ("attemptId");
CREATE INDEX "agent_usage_reservation_owner_idx" ON "agent_usage_reservation" USING btree ("userId", "state", "expiresAt");
CREATE INDEX "agent_usage_reservation_expiry_idx" ON "agent_usage_reservation" USING btree ("expiresAt");
CREATE UNIQUE INDEX "agent_usage_reservation_record_idx" ON "agent_usage_reservation" USING btree ("usageRecordId");

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "agent_usage_reservation"
    ADD CONSTRAINT "agent_usage_reservation_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "agent_usage_reservation"
    ADD CONSTRAINT "agent_usage_reservation_fk_1"
    FOREIGN KEY("usageRecordId")
    REFERENCES "agent_usage_record"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261203201208353-reader-usage', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261203201208353-reader-usage', "timestamp" = now();

--
-- MIGRATION VERSION FOR serverpod
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('serverpod', '20260824182259319', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20260824182259319', "timestamp" = now();

--
-- MIGRATION VERSION FOR serverpod_auth_idp
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('serverpod_auth_idp', '20261015164015382', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261015164015382', "timestamp" = now();

--
-- MIGRATION VERSION FOR serverpod_auth_core
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('serverpod_auth_core', '20260924105232991', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20260924105232991', "timestamp" = now();


COMMIT;
