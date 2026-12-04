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
-- ACTION CREATE TABLE
--
CREATE TABLE "account_charge" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "accountId" uuid NOT NULL,
    "transactionId" uuid NOT NULL,
    "kind" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "account_charge_transaction_unique_idx" ON "account_charge" USING btree ("transactionId");
CREATE INDEX "account_charge_account_idx" ON "account_charge" USING btree ("accountId");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "account_document" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "accountId" uuid NOT NULL,
    "fileName" text NOT NULL,
    "mimeType" text NOT NULL,
    "sizeBytes" bigint NOT NULL,
    "expiresAt" timestamp without time zone,
    "digest" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "account_document_account_idx" ON "account_document" USING btree ("accountId", "createdAt");
CREATE INDEX "account_document_expiry_idx" ON "account_document" USING btree ("entityId", "expiresAt");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "account_terms" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "accountId" uuid NOT NULL,
    "product" text NOT NULL,
    "lender" text,
    "rateBps" bigint,
    "promoRateBps" bigint,
    "promoEndsOn" timestamp without time zone,
    "deferredInterest" boolean NOT NULL DEFAULT false,
    "creditLimitMinor" bigint,
    "minimumPercentBps" bigint,
    "minimumPlusInterest" boolean NOT NULL DEFAULT false,
    "minimumFloorMinor" bigint,
    "paymentDay" bigint,
    "statementDay" bigint,
    "scheduledPaymentMinor" bigint,
    "principalMinor" bigint,
    "depositMinor" bigint,
    "termMonths" bigint,
    "firstPaymentOn" timestamp without time zone,
    "finalPaymentMinor" bigint,
    "distanceUnit" text,
    "annualDistance" bigint,
    "excessDistanceMilliMinor" bigint,
    "distanceAtStart" bigint,
    "distanceNow" bigint,
    "distanceNowOn" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "account_terms_account_unique_idx" ON "account_terms" USING btree ("accountId");

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "account_charge"
    ADD CONSTRAINT "account_charge_fk_0"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "account_charge"
    ADD CONSTRAINT "account_charge_fk_1"
    FOREIGN KEY("transactionId")
    REFERENCES "transaction"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "account_document"
    ADD CONSTRAINT "account_document_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "account_document"
    ADD CONSTRAINT "account_document_fk_1"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "account_terms"
    ADD CONSTRAINT "account_terms_fk_0"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261204105019268-account-terms-charges-and-documents', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261204105019268-account-terms-charges-and-documents', "timestamp" = now();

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
