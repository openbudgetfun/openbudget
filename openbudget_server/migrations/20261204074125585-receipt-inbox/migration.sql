BEGIN;

--
-- ACTION ALTER TABLE
--
ALTER TABLE "receipt_attachment" ADD COLUMN "inboxUpload" boolean NOT NULL DEFAULT false;
ALTER TABLE "receipt_attachment" ADD COLUMN "inboxKeptAt" timestamp without time zone;
CREATE INDEX "receipt_attachment_inbox_idx" ON "receipt_attachment" USING btree ("entityId", "inboxUpload", "inboxKeptAt", "id");

--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261204074125585-receipt-inbox', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261204074125585-receipt-inbox', "timestamp" = now();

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
