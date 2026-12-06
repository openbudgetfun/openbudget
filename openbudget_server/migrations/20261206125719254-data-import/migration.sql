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
CREATE TABLE "data_import" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "userId" uuid NOT NULL,
    "source" text NOT NULL,
    "status" text NOT NULL,
    "fileNames" json NOT NULL,
    "summary" json,
    "progress" json,
    "error" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "appliedAt" timestamp without time zone
);

-- Indexes
CREATE INDEX "data_import_entity_idx" ON "data_import" USING btree ("entityId", "createdAt");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "data_import_blob" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "dataImportId" uuid NOT NULL,
    "name" text NOT NULL,
    "partIndex" bigint NOT NULL,
    "content" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "data_import_blob_part_unique_idx" ON "data_import_blob" USING btree ("dataImportId", "name", "partIndex");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "data_import_link" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "scope" text NOT NULL,
    "kind" text NOT NULL,
    "sourceId" text NOT NULL,
    "targetId" uuid,
    "dataImportId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "data_import_link_source_unique_idx" ON "data_import_link" USING btree ("entityId", "scope", "kind", "sourceId");

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "data_import"
    ADD CONSTRAINT "data_import_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "data_import_blob"
    ADD CONSTRAINT "data_import_blob_fk_0"
    FOREIGN KEY("dataImportId")
    REFERENCES "data_import"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "data_import_link"
    ADD CONSTRAINT "data_import_link_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261206125719254-data-import', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261206125719254-data-import', "timestamp" = now();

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
