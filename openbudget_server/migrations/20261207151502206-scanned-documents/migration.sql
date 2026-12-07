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
CREATE TABLE "document_link" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "documentId" uuid NOT NULL,
    "transactionId" uuid,
    "accountId" uuid,
    "suggested" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "document_link_document_idx" ON "document_link" USING btree ("documentId", "createdAt");
CREATE INDEX "document_link_transaction_idx" ON "document_link" USING btree ("transactionId");
CREATE INDEX "document_link_account_idx" ON "document_link" USING btree ("accountId");

--
-- ACTION ALTER TABLE
--
ALTER TABLE "receipt_attachment" ADD COLUMN "title" text;
ALTER TABLE "receipt_attachment" ADD COLUMN "pageCount" bigint;
ALTER TABLE "receipt_attachment" ADD COLUMN "readDate" timestamp without time zone;
ALTER TABLE "receipt_attachment" ADD COLUMN "read" boolean NOT NULL DEFAULT false;
--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "document_link"
    ADD CONSTRAINT "document_link_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "document_link"
    ADD CONSTRAINT "document_link_fk_1"
    FOREIGN KEY("documentId")
    REFERENCES "receipt_attachment"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "document_link"
    ADD CONSTRAINT "document_link_fk_2"
    FOREIGN KEY("transactionId")
    REFERENCES "transaction"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "document_link"
    ADD CONSTRAINT "document_link_fk_3"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261207151502206-scanned-documents', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261207151502206-scanned-documents', "timestamp" = now();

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
