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
CREATE TABLE "contact" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "name" text NOT NULL,
    "email" text,
    "phone" text,
    "taxNumber" text,
    "addressLines" text,
    "city" text,
    "region" text,
    "postalCode" text,
    "countryCode" text,
    "isCustomer" boolean NOT NULL DEFAULT true,
    "isSupplier" boolean NOT NULL DEFAULT false,
    "sourceId" text,
    "archivedAt" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "contact_entity_name_idx" ON "contact" USING btree ("entityId", "name");
CREATE UNIQUE INDEX "contact_entity_source_unique_idx" ON "contact" USING btree ("entityId", "sourceId");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "invoice" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "contactId" uuid,
    "status" text NOT NULL DEFAULT 'draft'::text,
    "number" text,
    "reference" text,
    "currencyCode" text NOT NULL,
    "issueDate" timestamp without time zone NOT NULL,
    "supplyDate" timestamp without time zone,
    "dueDate" timestamp without time zone NOT NULL,
    "taxInclusive" boolean NOT NULL DEFAULT false,
    "taxRounding" text NOT NULL DEFAULT 'perLine'::text,
    "taxRegistered" boolean NOT NULL DEFAULT false,
    "subtotalMinor" bigint NOT NULL DEFAULT 0,
    "taxMinor" bigint NOT NULL DEFAULT 0,
    "totalMinor" bigint NOT NULL DEFAULT 0,
    "paidMinor" bigint NOT NULL DEFAULT 0,
    "taxInTaxCurrencyMinor" bigint,
    "taxCurrencyRate" text,
    "taxCurrencyRateDate" timestamp without time zone,
    "customerName" text,
    "customerEmail" text,
    "customerAddress" text,
    "customerTaxNumber" text,
    "notes" text,
    "supplierName" text,
    "supplierAddress" text,
    "supplierTaxNumber" text,
    "remindersEnabled" boolean NOT NULL DEFAULT true,
    "remindersSent" bigint NOT NULL DEFAULT 0,
    "lastReminderAt" timestamp without time zone,
    "publicToken" text,
    "pdfPath" text,
    "pdfSha256" text,
    "source" text NOT NULL DEFAULT 'created'::text,
    "sourceId" text,
    "issuedAt" timestamp without time zone,
    "firstSentAt" timestamp without time zone,
    "voidedAt" timestamp without time zone,
    "voidReason" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "invoice_entity_status_due_idx" ON "invoice" USING btree ("entityId", "status", "dueDate");
CREATE UNIQUE INDEX "invoice_entity_number_unique_idx" ON "invoice" USING btree ("entityId", "number");
CREATE UNIQUE INDEX "invoice_public_token_unique_idx" ON "invoice" USING btree ("publicToken");
CREATE UNIQUE INDEX "invoice_entity_source_unique_idx" ON "invoice" USING btree ("entityId", "sourceId");
CREATE INDEX "invoice_contact_idx" ON "invoice" USING btree ("contactId");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "invoice_delivery" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "invoiceId" uuid NOT NULL,
    "kind" text NOT NULL,
    "toEmail" text,
    "subject" text,
    "succeeded" boolean NOT NULL,
    "failure" text,
    "pdfSha256" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "invoice_delivery_invoice_idx" ON "invoice_delivery" USING btree ("invoiceId", "createdAt");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "invoice_line" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "invoiceId" uuid NOT NULL,
    "position" bigint NOT NULL,
    "description" text NOT NULL,
    "quantityThousandths" bigint NOT NULL,
    "unitPriceMinor" bigint NOT NULL,
    "discountBasisPoints" bigint NOT NULL DEFAULT 0,
    "taxKind" text NOT NULL DEFAULT 'standard'::text,
    "taxRateBasisPoints" bigint NOT NULL DEFAULT 0,
    "netMinor" bigint NOT NULL,
    "taxMinor" bigint NOT NULL,
    "grossMinor" bigint NOT NULL
);

-- Indexes
CREATE INDEX "invoice_line_invoice_position_idx" ON "invoice_line" USING btree ("invoiceId", "position");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "invoice_payment" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "invoiceId" uuid NOT NULL,
    "amountMinor" bigint NOT NULL,
    "paidOn" timestamp without time zone NOT NULL,
    "transactionId" uuid,
    "note" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "invoice_payment_invoice_idx" ON "invoice_payment" USING btree ("invoiceId");
CREATE INDEX "invoice_payment_transaction_idx" ON "invoice_payment" USING btree ("transactionId");

--
-- ACTION CREATE TABLE
--
CREATE TABLE "invoice_profile" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "tradingName" text NOT NULL,
    "legalName" text,
    "address" text,
    "email" text,
    "phone" text,
    "website" text,
    "taxRegistered" boolean NOT NULL DEFAULT false,
    "taxNumber" text,
    "companyNumber" text,
    "paymentDetails" text,
    "footer" text,
    "accentColor" text NOT NULL DEFAULT '#0F766E'::text,
    "logoPath" text,
    "logoMimeType" text,
    "logoToken" text,
    "paymentTermsDays" bigint NOT NULL DEFAULT 30,
    "defaultTaxRateBasisPoints" bigint NOT NULL DEFAULT 0,
    "taxRounding" text NOT NULL DEFAULT 'perLine'::text,
    "numberPrefix" text NOT NULL DEFAULT 'INV-'::text,
    "numberWidth" bigint NOT NULL DEFAULT 4,
    "nextNumber" bigint NOT NULL DEFAULT 1,
    "remindersEnabled" boolean NOT NULL DEFAULT true,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "invoice_profile_entity_unique_idx" ON "invoice_profile" USING btree ("entityId");
CREATE UNIQUE INDEX "invoice_profile_logo_token_unique_idx" ON "invoice_profile" USING btree ("logoToken");

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "contact"
    ADD CONSTRAINT "contact_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "invoice"
    ADD CONSTRAINT "invoice_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "invoice"
    ADD CONSTRAINT "invoice_fk_1"
    FOREIGN KEY("contactId")
    REFERENCES "contact"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "invoice_delivery"
    ADD CONSTRAINT "invoice_delivery_fk_0"
    FOREIGN KEY("invoiceId")
    REFERENCES "invoice"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "invoice_line"
    ADD CONSTRAINT "invoice_line_fk_0"
    FOREIGN KEY("invoiceId")
    REFERENCES "invoice"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "invoice_payment"
    ADD CONSTRAINT "invoice_payment_fk_0"
    FOREIGN KEY("invoiceId")
    REFERENCES "invoice"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "invoice_payment"
    ADD CONSTRAINT "invoice_payment_fk_1"
    FOREIGN KEY("transactionId")
    REFERENCES "transaction"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- ACTION CREATE FOREIGN KEY
--
ALTER TABLE ONLY "invoice_profile"
    ADD CONSTRAINT "invoice_profile_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261206124712644-invoices', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261206124712644-invoices', "timestamp" = now();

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
