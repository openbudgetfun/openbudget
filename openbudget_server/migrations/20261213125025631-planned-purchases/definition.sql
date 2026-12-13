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
-- Class Account as table account
--
CREATE TABLE "account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "name" text NOT NULL,
    "kind" text NOT NULL,
    "currencyCode" text NOT NULL,
    "balanceSource" text NOT NULL,
    "balanceMinor" bigint NOT NULL DEFAULT 0,
    "onBudget" boolean NOT NULL DEFAULT false,
    "institutionId" uuid,
    "plaidConnectionId" uuid,
    "plaidAccountId" text,
    "reportedBalanceMinor" bigint,
    "reportedBalanceAt" timestamp without time zone,
    "ledgerAccountId" uuid,
    "reconciledThroughDate" timestamp without time zone,
    "note" text,
    "sortOrder" bigint NOT NULL DEFAULT 0,
    "closedAt" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "account_entity_idx" ON "account" USING btree ("entityId", "sortOrder");
CREATE UNIQUE INDEX "account_plaid_unique_idx" ON "account" USING btree ("plaidConnectionId", "plaidAccountId");
CREATE UNIQUE INDEX "account_ledger_account_unique_idx" ON "account" USING btree ("ledgerAccountId");

--
-- Class AccountValuation as table account_valuation
--
CREATE TABLE "account_valuation" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "accountId" uuid NOT NULL,
    "valuationDate" timestamp without time zone NOT NULL,
    "valueMinor" bigint NOT NULL,
    "source" text NOT NULL,
    "note" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "account_valuation_account_date_unique_idx" ON "account_valuation" USING btree ("accountId", "valuationDate");

--
-- Class AgentAccessToken as table agent_access_token
--
CREATE TABLE "agent_access_token" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "name" text NOT NULL,
    "tokenHash" text NOT NULL,
    "tokenPrefix" text NOT NULL,
    "canPropose" boolean NOT NULL,
    "canWrite" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "lastUsedAt" timestamp without time zone,
    "revokedAt" timestamp without time zone
);

-- Indexes
CREATE UNIQUE INDEX "agent_access_token_hash_unique_idx" ON "agent_access_token" USING btree ("tokenHash");
CREATE INDEX "agent_access_token_user_idx" ON "agent_access_token" USING btree ("userId", "createdAt");

--
-- Class AgentConversation as table agent_conversation
--
CREATE TABLE "agent_conversation" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "entityId" uuid NOT NULL,
    "title" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "agent_conversation_entity_idx" ON "agent_conversation" USING btree ("entityId", "updatedAt");
CREATE INDEX "agent_conversation_user_idx" ON "agent_conversation" USING btree ("userId");

--
-- Class AgentMessage as table agent_message
--
CREATE TABLE "agent_message" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "conversationId" uuid NOT NULL,
    "role" text NOT NULL,
    "content" text NOT NULL,
    "toolCallsJson" text,
    "toolCallId" text,
    "citationsJson" text,
    "touchesTaxOrInvestment" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "agent_message_conversation_idx" ON "agent_message" USING btree ("conversationId", "createdAt");

--
-- Class AgentOAuthClient as table agent_oauth_client
--
CREATE TABLE "agent_oauth_client" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "clientId" text NOT NULL,
    "clientName" text NOT NULL,
    "redirectUris" json NOT NULL,
    "registration" text NOT NULL,
    "clientUri" text,
    "rotateRefreshTokens" boolean NOT NULL DEFAULT true,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "fetchedAt" timestamp without time zone
);

-- Indexes
CREATE UNIQUE INDEX "agent_oauth_client_id_unique_idx" ON "agent_oauth_client" USING btree ("clientId");

--
-- Class AgentOAuthGrant as table agent_oauth_grant
--
CREATE TABLE "agent_oauth_grant" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "clientId" text NOT NULL,
    "clientName" text NOT NULL,
    "accessLevel" text NOT NULL,
    "resource" text NOT NULL,
    "refreshTokenHash" text NOT NULL,
    "refreshExpiresAt" timestamp without time zone NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "lastUsedAt" timestamp without time zone,
    "revokedAt" timestamp without time zone
);

-- Indexes
CREATE UNIQUE INDEX "agent_oauth_grant_refresh_unique_idx" ON "agent_oauth_grant" USING btree ("refreshTokenHash");
CREATE INDEX "agent_oauth_grant_user_idx" ON "agent_oauth_grant" USING btree ("userId", "createdAt");

--
-- Class AgentOAuthRequest as table agent_oauth_request
--
CREATE TABLE "agent_oauth_request" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "handle" text NOT NULL,
    "clientId" text NOT NULL,
    "redirectUri" text NOT NULL,
    "state" text,
    "codeChallenge" text NOT NULL,
    "scope" text NOT NULL,
    "resource" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "expiresAt" timestamp without time zone NOT NULL,
    "userId" uuid,
    "accessLevel" text,
    "codeHash" text,
    "codeExpiresAt" timestamp without time zone,
    "usedAt" timestamp without time zone,
    "deniedAt" timestamp without time zone,
    "grantId" uuid
);

-- Indexes
CREATE UNIQUE INDEX "agent_oauth_request_handle_unique_idx" ON "agent_oauth_request" USING btree ("handle");
CREATE INDEX "agent_oauth_request_code_idx" ON "agent_oauth_request" USING btree ("codeHash");
CREATE INDEX "agent_oauth_request_expiry_idx" ON "agent_oauth_request" USING btree ("expiresAt");

--
-- Class AgentProposal as table agent_proposal
--
CREATE TABLE "agent_proposal" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "entityId" uuid NOT NULL,
    "conversationId" uuid,
    "kind" text NOT NULL,
    "payloadJson" text NOT NULL,
    "summary" text NOT NULL,
    "status" text NOT NULL DEFAULT 'pending'::text,
    "rulesVersion" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "resolvedAt" timestamp without time zone
);

-- Indexes
CREATE INDEX "agent_proposal_entity_status_idx" ON "agent_proposal" USING btree ("entityId", "status");
CREATE INDEX "agent_proposal_user_idx" ON "agent_proposal" USING btree ("userId", "createdAt");

--
-- Class AgentProviderSettings as table agent_provider_settings
--
CREATE TABLE "agent_provider_settings" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "baseUrl" text NOT NULL,
    "model" text NOT NULL,
    "encryptedApiKey" text NOT NULL,
    "nonce" text NOT NULL,
    "keyHint" text NOT NULL,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "agent_provider_settings_user_unique_idx" ON "agent_provider_settings" USING btree ("userId");

--
-- Class AgentUsageRecord as table agent_usage_record
--
CREATE TABLE "agent_usage_record" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "conversationId" uuid,
    "provider" text NOT NULL,
    "model" text NOT NULL,
    "promptTokens" bigint NOT NULL,
    "cachedTokens" bigint NOT NULL,
    "completionTokens" bigint NOT NULL,
    "costMicroUsd" bigint NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "allowancePeriodStart" timestamp without time zone,
    "allowancePeriodEnd" timestamp without time zone
);

-- Indexes
CREATE INDEX "agent_usage_user_idx" ON "agent_usage_record" USING btree ("userId", "createdAt");
CREATE INDEX "agent_usage_conversation_idx" ON "agent_usage_record" USING btree ("conversationId");
CREATE INDEX "agent_usage_user_period_end_idx" ON "agent_usage_record" USING btree ("userId", "allowancePeriodEnd");

--
-- Class AgentUsageReservation as table agent_usage_reservation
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
-- Class AgentView as table agent_view
--
CREATE TABLE "agent_view" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "entityId" uuid,
    "title" text NOT NULL,
    "source" text NOT NULL,
    "dataJson" text NOT NULL,
    "appName" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "expiresAt" timestamp without time zone NOT NULL
);

-- Indexes
CREATE INDEX "agent_view_user_idx" ON "agent_view" USING btree ("userId", "createdAt");
CREATE INDEX "agent_view_expires_idx" ON "agent_view" USING btree ("expiresAt");

--
-- Class AssetPrice as table asset_price
--
CREATE TABLE "asset_price" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "network" text NOT NULL,
    "assetId" text NOT NULL,
    "symbol" text,
    "currencyCode" text NOT NULL,
    "unitPrice" text NOT NULL,
    "source" text NOT NULL,
    "fetchedAt" timestamp without time zone NOT NULL,
    "expiresAt" timestamp without time zone NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "asset_price_network_asset_unique_idx" ON "asset_price" USING btree ("network", "assetId");
CREATE INDEX "asset_price_expires_idx" ON "asset_price" USING btree ("expiresAt");

--
-- Class AuditEvent as table audit_event
--
CREATE TABLE "audit_event" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "actorId" uuid NOT NULL,
    "action" text NOT NULL,
    "subjectType" text,
    "subjectId" uuid,
    "payloadJson" text NOT NULL DEFAULT '{}'::text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "audit_event_entity_created_idx" ON "audit_event" USING btree ("entityId", "createdAt");

--
-- Class BudgetTemplate as table budget_template
--
CREATE TABLE "budget_template" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "name" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "budget_template_entity_idx" ON "budget_template" USING btree ("entityId");

--
-- Class BudgetTemplateLine as table budget_template_line
--
CREATE TABLE "budget_template_line" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "templateId" uuid NOT NULL,
    "envelopeId" uuid NOT NULL,
    "allocatedMinor" bigint NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "budget_template_line_unique_idx" ON "budget_template_line" USING btree ("templateId", "envelopeId");

--
-- Class Category as table category
--
CREATE TABLE "category" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "name" text NOT NULL,
    "sortOrder" bigint NOT NULL DEFAULT 0,
    "isHidden" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "category_entity_idx" ON "category" USING btree ("entityId", "sortOrder");

--
-- Class Contact as table contact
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
-- Class DataImport as table data_import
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
-- Class DataImportBlob as table data_import_blob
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
-- Class DataImportLink as table data_import_link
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
-- Class DocumentLink as table document_link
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
-- Class Entitlement as table entitlement
--
CREATE TABLE "entitlement" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "source" text NOT NULL,
    "externalId" text NOT NULL,
    "status" text NOT NULL,
    "planId" text,
    "currentPeriodStart" timestamp without time zone NOT NULL,
    "currentPeriodEnd" timestamp without time zone NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "entitlement_rail_unique_idx" ON "entitlement" USING btree ("source", "externalId");
CREATE INDEX "entitlement_user_idx" ON "entitlement" USING btree ("userId");

--
-- Class Entity as table entity
--
CREATE TABLE "entity" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "ownerId" uuid NOT NULL,
    "name" text NOT NULL,
    "kind" text NOT NULL,
    "countryCode" text NOT NULL,
    "baseCurrencyCode" text NOT NULL,
    "timeZone" text NOT NULL,
    "accountingMode" text NOT NULL DEFAULT 'envelope'::text,
    "fiscalYearEndMonth" bigint NOT NULL,
    "fiscalYearEndDay" bigint NOT NULL,
    "includeInNetWorth" boolean NOT NULL DEFAULT true,
    "linkedPersonalEntityId" uuid,
    "sortOrder" bigint NOT NULL DEFAULT 0,
    "archivedAt" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "entity_owner_idx" ON "entity" USING btree ("ownerId", "sortOrder");
CREATE INDEX "entity_linked_personal_idx" ON "entity" USING btree ("linkedPersonalEntityId");

--
-- Class EntityInvite as table entity_invite
--
CREATE TABLE "entity_invite" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "email" text,
    "role" text NOT NULL,
    "tokenHash" text NOT NULL,
    "invitedById" uuid,
    "expiresAt" timestamp without time zone NOT NULL,
    "acceptedAt" timestamp without time zone,
    "acceptedById" uuid,
    "revokedAt" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "entity_invite_token_hash_unique_idx" ON "entity_invite" USING btree ("tokenHash");
CREATE INDEX "entity_invite_entity_idx" ON "entity_invite" USING btree ("entityId", "createdAt");

--
-- Class EntityMember as table entity_member
--
CREATE TABLE "entity_member" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "userId" uuid NOT NULL,
    "role" text NOT NULL,
    "invitedById" uuid,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "entity_member_entity_user_unique_idx" ON "entity_member" USING btree ("entityId", "userId");
CREATE INDEX "entity_member_user_idx" ON "entity_member" USING btree ("userId");

--
-- Class Envelope as table envelope
--
CREATE TABLE "envelope" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "categoryId" uuid NOT NULL,
    "name" text NOT NULL,
    "sortOrder" bigint NOT NULL DEFAULT 0,
    "note" text,
    "taxCategoryCode" text,
    "defaultLedgerAccountId" uuid,
    "isHidden" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "envelope_entity_idx" ON "envelope" USING btree ("entityId");
CREATE INDEX "envelope_category_idx" ON "envelope" USING btree ("categoryId", "sortOrder");

--
-- Class EnvelopeGoal as table envelope_goal
--
CREATE TABLE "envelope_goal" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "envelopeId" uuid NOT NULL,
    "kind" text NOT NULL,
    "amountMinor" bigint NOT NULL,
    "targetDate" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "envelope_goal_envelope_unique_idx" ON "envelope_goal" USING btree ("envelopeId");

--
-- Class FxRate as table fx_rate
--
CREATE TABLE "fx_rate" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "rateDate" timestamp without time zone NOT NULL,
    "currencyCode" text NOT NULL,
    "rate" text NOT NULL,
    "provider" text NOT NULL,
    "fetchedAt" timestamp without time zone NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "fx_rate_currency_date_unique_idx" ON "fx_rate" USING btree ("currencyCode", "rateDate");
CREATE INDEX "fx_rate_date_idx" ON "fx_rate" USING btree ("rateDate");

--
-- Class ImaginedScenario as table imagined_scenario
--
CREATE TABLE "imagined_scenario" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "title" text NOT NULL,
    "ideaId" text,
    "requestJson" text NOT NULL,
    "takeHomeMonthlyMinor" bigint NOT NULL,
    "leftOverMonthlyMinor" bigint NOT NULL,
    "currencyCode" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "imagined_scenario_entity_idx" ON "imagined_scenario" USING btree ("entityId");

--
-- Class Institution as table institution
--
CREATE TABLE "institution" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "slug" text NOT NULL,
    "name" text NOT NULL,
    "website" text,
    "plaidInstitutionId" text,
    "isDigitalBank" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "institution_slug_idx" ON "institution" USING btree ("slug");
CREATE INDEX "institution_name_idx" ON "institution" USING btree ("name");

--
-- Class InstitutionLocation as table institution_location
--
CREATE TABLE "institution_location" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "institutionId" uuid NOT NULL,
    "locationCode" text NOT NULL,
    "isPopular" boolean NOT NULL DEFAULT false,
    "popularityRank" bigint,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "institution_location_institution_idx" ON "institution_location" USING btree ("institutionId");
CREATE INDEX "institution_location_code_idx" ON "institution_location" USING btree ("locationCode", "isPopular", "popularityRank");
CREATE UNIQUE INDEX "institution_location_unique_idx" ON "institution_location" USING btree ("institutionId", "locationCode");

--
-- Class Invoice as table invoice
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
-- Class InvoiceDelivery as table invoice_delivery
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
-- Class InvoiceLine as table invoice_line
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
-- Class InvoicePayment as table invoice_payment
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
-- Class InvoiceProfile as table invoice_profile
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
-- Class Journal as table journal
--
CREATE TABLE "journal" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "date" timestamp without time zone NOT NULL,
    "reference" text NOT NULL DEFAULT ''::text,
    "narration" text,
    "status" text NOT NULL DEFAULT 'draft'::text,
    "source" text NOT NULL DEFAULT 'manual'::text,
    "sourceTransactionId" uuid,
    "sourceRevision" bigint,
    "postedAt" timestamp without time zone,
    "postedBy" uuid,
    "reversalOfJournalId" uuid,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "journal_entity_date_idx" ON "journal" USING btree ("entityId", "date");
CREATE INDEX "journal_entity_status_idx" ON "journal" USING btree ("entityId", "status");
CREATE UNIQUE INDEX "journal_source_transaction_unique_idx" ON "journal" USING btree ("sourceTransactionId", "sourceRevision");
CREATE INDEX "journal_reversal_of_idx" ON "journal" USING btree ("reversalOfJournalId");

--
-- Class JournalLine as table journal_line
--
CREATE TABLE "journal_line" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "journalId" uuid NOT NULL,
    "ledgerAccountId" uuid NOT NULL,
    "description" text,
    "lineNumber" bigint NOT NULL DEFAULT 0,
    "debitMinor" bigint NOT NULL DEFAULT 0,
    "creditMinor" bigint NOT NULL DEFAULT 0,
    "currencyCode" text NOT NULL,
    "baseDebitMinor" bigint NOT NULL DEFAULT 0,
    "baseCreditMinor" bigint NOT NULL DEFAULT 0,
    "fxRate" text NOT NULL DEFAULT '1'::text,
    "fxRateDate" timestamp without time zone NOT NULL,
    "fxRateSource" text NOT NULL DEFAULT 'identity'::text,
    "taxCode" text
);

-- Indexes
CREATE INDEX "journal_line_journal_idx" ON "journal_line" USING btree ("journalId");
CREATE INDEX "journal_line_ledger_account_idx" ON "journal_line" USING btree ("ledgerAccountId");
CREATE UNIQUE INDEX "journal_line_journal_line_number_idx" ON "journal_line" USING btree ("journalId", "lineNumber");

--
-- Class LedgerAccount as table ledger_account
--
CREATE TABLE "ledger_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "code" text NOT NULL,
    "name" text NOT NULL,
    "type" text NOT NULL,
    "systemRole" text,
    "currencyCode" text,
    "taxCategoryCode" text,
    "archivedAt" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "ledger_account_entity_code_unique_idx" ON "ledger_account" USING btree ("entityId", "code");
CREATE UNIQUE INDEX "ledger_account_entity_role_unique_idx" ON "ledger_account" USING btree ("entityId", "systemRole");

--
-- Class LedgerPeriodLock as table ledger_period_lock
--
CREATE TABLE "ledger_period_lock" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "lockDate" timestamp without time zone NOT NULL,
    "setBy" uuid NOT NULL,
    "setAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "ledger_period_lock_entity_unique_idx" ON "ledger_period_lock" USING btree ("entityId");

--
-- Class LifeGoal as table life_goal
--
CREATE TABLE "life_goal" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "envelopeId" uuid,
    "kind" text NOT NULL,
    "title" text NOT NULL,
    "targetMinor" bigint NOT NULL,
    "currencyCode" text NOT NULL,
    "targetDate" timestamp without time zone NOT NULL,
    "answersJson" text NOT NULL,
    "growthBps" bigint NOT NULL DEFAULT 0,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "life_goal_entity_idx" ON "life_goal" USING btree ("entityId");

--
-- Class LifePreference as table life_preference
--
CREATE TABLE "life_preference" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "topic" text NOT NULL,
    "statement" text NOT NULL,
    "importance" bigint NOT NULL,
    "questionKey" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "life_preference_entity_idx" ON "life_preference" USING btree ("entityId", "topic");
CREATE INDEX "life_preference_question_idx" ON "life_preference" USING btree ("entityId", "questionKey");

--
-- Class MonthlyAllocation as table monthly_allocation
--
CREATE TABLE "monthly_allocation" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "envelopeId" uuid NOT NULL,
    "month" bigint NOT NULL,
    "allocatedMinor" bigint NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "monthly_allocation_envelope_month_unique_idx" ON "monthly_allocation" USING btree ("envelopeId", "month");
CREATE INDEX "monthly_allocation_entity_month_idx" ON "monthly_allocation" USING btree ("entityId", "month");

--
-- Class Notice as table notice
--
CREATE TABLE "notice" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "kind" text NOT NULL,
    "status" text NOT NULL DEFAULT 'open'::text,
    "issuer" text NOT NULL,
    "reference" text,
    "currencyCode" text NOT NULL,
    "fullAmountMinor" bigint NOT NULL,
    "issuedOn" timestamp without time zone NOT NULL,
    "offenceOn" timestamp without time zone,
    "stages" json NOT NULL,
    "deadlines" json NOT NULL,
    "appealTo" text,
    "steps" json,
    "paidMinor" bigint,
    "paidOn" timestamp without time zone,
    "remindByEmail" boolean NOT NULL DEFAULT true,
    "lastRemindedOn" timestamp without time zone,
    "note" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "notice_entity_idx" ON "notice" USING btree ("entityId", "status");

--
-- Class Payee as table payee
--
CREATE TABLE "payee" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "name" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "payee_entity_name_unique_idx" ON "payee" USING btree ("entityId", "name");

--
-- Class PlaidConnection as table plaid_connection
--
CREATE TABLE "plaid_connection" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "plaidItemId" text NOT NULL,
    "accessTokenCiphertext" text,
    "accessTokenNonce" text,
    "plaidInstitutionId" text,
    "institutionName" text,
    "transactionsCursor" text,
    "syncStatus" text NOT NULL DEFAULT 'pending'::text,
    "lastSyncedAt" timestamp without time zone,
    "lastSyncError" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "plaid_connection_item_unique_idx" ON "plaid_connection" USING btree ("plaidItemId");
CREATE INDEX "plaid_connection_entity_idx" ON "plaid_connection" USING btree ("entityId");

--
-- Class ProjectDraft as table project_draft
--
CREATE TABLE "project_draft" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "entityId" uuid NOT NULL,
    "title" text NOT NULL,
    "planJson" text NOT NULL,
    "revision" bigint NOT NULL,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "project_owner_idx" ON "project_draft" USING btree ("userId", "entityId", "updatedAt");

--
-- Class PurchaseDecision as table purchase_decision
--
CREATE TABLE "purchase_decision" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "entityId" uuid NOT NULL,
    "title" text NOT NULL,
    "projectId" uuid,
    "selectedPlan" text,
    "planJson" text NOT NULL,
    "revision" bigint NOT NULL,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "purchase_owner_idx" ON "purchase_decision" USING btree ("userId", "entityId", "updatedAt");

--
-- Class PurchaseReference as table purchase_reference
--
CREATE TABLE "purchase_reference" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "entityId" uuid NOT NULL,
    "reference" text NOT NULL,
    "detailsJson" text NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "purchase_reference_idx" ON "purchase_reference" USING btree ("userId", "entityId", "reference");

--
-- Class ReceiptAttachment as table receipt_attachment
--
CREATE TABLE "receipt_attachment" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "journalId" uuid,
    "fileName" text NOT NULL,
    "mimeType" text NOT NULL,
    "sizeBytes" bigint NOT NULL,
    "expiresAt" timestamp without time zone,
    "inboxUpload" boolean NOT NULL DEFAULT false,
    "inboxKeptAt" timestamp without time zone,
    "digest" text,
    "storagePath" text,
    "optimized" boolean NOT NULL DEFAULT false,
    "originalSizeBytes" bigint,
    "review" json,
    "title" text,
    "pageCount" bigint,
    "readDate" timestamp without time zone,
    "read" boolean NOT NULL DEFAULT false,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "receipt_attachment_journal_idx" ON "receipt_attachment" USING btree ("journalId", "createdAt");
CREATE INDEX "receipt_attachment_expiry_idx" ON "receipt_attachment" USING btree ("entityId", "expiresAt");
CREATE INDEX "receipt_attachment_inbox_idx" ON "receipt_attachment" USING btree ("entityId", "inboxUpload", "inboxKeptAt", "id");

--
-- Class RecurringTransaction as table recurring_transaction
--
CREATE TABLE "recurring_transaction" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "accountId" uuid NOT NULL,
    "payeeId" uuid,
    "envelopeId" uuid,
    "description" text NOT NULL,
    "memo" text,
    "amountMinor" bigint NOT NULL,
    "frequency" text NOT NULL,
    "nextDate" timestamp without time zone NOT NULL,
    "endDate" timestamp without time zone,
    "isActive" boolean NOT NULL DEFAULT true,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "recurring_transaction_entity_idx" ON "recurring_transaction" USING btree ("entityId", "isActive");
CREATE INDEX "recurring_transaction_due_idx" ON "recurring_transaction" USING btree ("isActive", "nextDate");

--
-- Class SolanaBillingChallenge as table solana_billing_challenge
--
CREATE TABLE "solana_billing_challenge" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "message" text NOT NULL,
    "expiresAt" timestamp without time zone NOT NULL,
    "usedAt" timestamp without time zone,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "solana_billing_challenge_user_idx" ON "solana_billing_challenge" USING btree ("userId");
CREATE UNIQUE INDEX "solana_billing_challenge_message_idx" ON "solana_billing_challenge" USING btree ("message");

--
-- Class StripeCustomer as table stripe_customer
--
CREATE TABLE "stripe_customer" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "customerId" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "stripe_customer_user_idx" ON "stripe_customer" USING btree ("userId");
CREATE UNIQUE INDEX "stripe_customer_customer_idx" ON "stripe_customer" USING btree ("customerId");

--
-- Class TaxProfileRecord as table tax_profile
--
CREATE TABLE "tax_profile" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "profileJson" text NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "tax_profile_entity_unique_idx" ON "tax_profile" USING btree ("entityId");

--
-- Class Transaction as table transaction
--
CREATE TABLE "transaction" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "accountId" uuid NOT NULL,
    "date" timestamp without time zone NOT NULL,
    "amountMinor" bigint NOT NULL,
    "baseAmountMinor" bigint NOT NULL,
    "fxRate" text NOT NULL DEFAULT '1'::text,
    "fxRateDate" timestamp without time zone NOT NULL,
    "fxRateSource" text NOT NULL DEFAULT 'identity'::text,
    "kind" text NOT NULL DEFAULT 'standard'::text,
    "status" text NOT NULL DEFAULT 'uncleared'::text,
    "flag" text,
    "payeeId" uuid,
    "description" text NOT NULL DEFAULT ''::text,
    "memo" text,
    "externalId" text,
    "recurringTransactionId" uuid,
    "revision" bigint NOT NULL DEFAULT 0,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "transaction_entity_date_idx" ON "transaction" USING btree ("entityId", "date");
CREATE INDEX "transaction_account_date_idx" ON "transaction" USING btree ("accountId", "date");
CREATE INDEX "transaction_payee_idx" ON "transaction" USING btree ("payeeId");
CREATE INDEX "transaction_recurring_idx" ON "transaction" USING btree ("recurringTransactionId");
CREATE UNIQUE INDEX "transaction_account_external_unique_idx" ON "transaction" USING btree ("accountId", "externalId");

--
-- Class TransactionLine as table transaction_line
--
CREATE TABLE "transaction_line" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "transactionId" uuid NOT NULL,
    "amountMinor" bigint NOT NULL,
    "baseAmountMinor" bigint NOT NULL,
    "envelopeId" uuid,
    "ledgerAccountId" uuid,
    "taxCategoryCode" text,
    "businessUsePercent" bigint,
    "salesTaxMinor" bigint,
    "memo" text,
    "sortOrder" bigint NOT NULL DEFAULT 0
);

-- Indexes
CREATE INDEX "transaction_line_transaction_idx" ON "transaction_line" USING btree ("transactionId");
CREATE INDEX "transaction_line_envelope_idx" ON "transaction_line" USING btree ("envelopeId");
CREATE INDEX "transaction_line_ledger_account_idx" ON "transaction_line" USING btree ("ledgerAccountId");

--
-- Class TransactionRule as table transaction_rule
--
CREATE TABLE "transaction_rule" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "payeeId" uuid NOT NULL,
    "envelopeId" uuid NOT NULL,
    "enabled" boolean NOT NULL DEFAULT true,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "transaction_rule_entity_idx" ON "transaction_rule" USING btree ("entityId");
CREATE UNIQUE INDEX "transaction_rule_payee_unique_idx" ON "transaction_rule" USING btree ("payeeId");

--
-- Class Transfer as table transfer
--
CREATE TABLE "transfer" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "fromTransactionId" uuid NOT NULL,
    "toTransactionId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "transfer_from_unique_idx" ON "transfer" USING btree ("fromTransactionId");
CREATE UNIQUE INDEX "transfer_to_unique_idx" ON "transfer" USING btree ("toTransactionId");

--
-- Class UserSettings as table user_settings
--
CREATE TABLE "user_settings" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "reportingCurrencyCode" text NOT NULL,
    "privateGuide" boolean NOT NULL DEFAULT false,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "user_settings_user_unique_idx" ON "user_settings" USING btree ("userId");

--
-- Class Wallet as table wallet
--
CREATE TABLE "wallet" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "entityId" uuid NOT NULL,
    "accountId" uuid NOT NULL,
    "network" text NOT NULL,
    "address" text NOT NULL,
    "scanNetworks" json,
    "descriptorCiphertext" text,
    "descriptorNonce" text,
    "label" text,
    "lastSignature" text,
    "syncStatus" text NOT NULL DEFAULT 'pending'::text,
    "lastSyncedAt" timestamp without time zone,
    "lastSyncError" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "wallet_account_unique_idx" ON "wallet" USING btree ("accountId");
CREATE UNIQUE INDEX "wallet_entity_network_address_unique_idx" ON "wallet" USING btree ("entityId", "network", "address");
CREATE INDEX "wallet_address_idx" ON "wallet" USING btree ("address");

--
-- Class WalletHolding as table wallet_holding
--
CREATE TABLE "wallet_holding" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "walletId" uuid NOT NULL,
    "network" text NOT NULL,
    "assetId" text NOT NULL,
    "position" text NOT NULL DEFAULT 'available'::text,
    "symbol" text,
    "name" text,
    "tokenProgram" text,
    "decimals" bigint NOT NULL,
    "quantityRaw" text NOT NULL,
    "isNft" boolean NOT NULL DEFAULT false,
    "spamVerdict" text NOT NULL DEFAULT 'clean'::text,
    "priceCurrencyCode" text,
    "unitPrice" text,
    "valueMinor" bigint,
    "priceSource" text,
    "priceQuality" text NOT NULL DEFAULT 'unpriced'::text,
    "priceConfidence" text,
    "priceAsOf" timestamp without time zone,
    "costBasisMinor" bigint,
    "realizedPnlMinor" bigint,
    "pnlAsOf" timestamp without time zone,
    "metadataJson" text,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "wallet_holding_wallet_asset_unique_idx" ON "wallet_holding" USING btree ("walletId", "network", "assetId", "position");
CREATE INDEX "wallet_holding_asset_idx" ON "wallet_holding" USING btree ("network", "assetId");

--
-- Class WalletNetworkState as table wallet_network_state
--
CREATE TABLE "wallet_network_state" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "walletId" uuid NOT NULL,
    "network" text NOT NULL,
    "lastReadAt" timestamp without time zone,
    "lastError" text,
    "historyCursor" text,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "wallet_network_state_wallet_network_unique_idx" ON "wallet_network_state" USING btree ("walletId", "network");

--
-- Class WalletPreviewRateWindow as table wallet_preview_rate_window
--
CREATE TABLE "wallet_preview_rate_window" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userId" uuid NOT NULL,
    "windowStart" timestamp without time zone NOT NULL,
    "requestCount" bigint NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "wallet_preview_rate_window_user_unique_idx" ON "wallet_preview_rate_window" USING btree ("userId");

--
-- Class WalletTransaction as table wallet_transaction
--
CREATE TABLE "wallet_transaction" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "walletId" uuid NOT NULL,
    "network" text NOT NULL,
    "signature" text NOT NULL,
    "slot" bigint NOT NULL,
    "occurredAt" timestamp without time zone,
    "description" text NOT NULL,
    "txType" text NOT NULL,
    "source" text NOT NULL,
    "interpretationConfidence" text,
    "programsJson" text,
    "nativeTransfersJson" text,
    "tokenTransfersJson" text,
    "pnlCurrencyCode" text,
    "costBasisMinor" bigint,
    "proceedsMinor" bigint,
    "realizedPnlMinor" bigint,
    "category" text,
    "tags" json,
    "memo" text,
    "rawJson" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE UNIQUE INDEX "wallet_transaction_wallet_signature_unique_idx" ON "wallet_transaction" USING btree ("walletId", "network", "signature");
CREATE INDEX "wallet_transaction_wallet_time_idx" ON "wallet_transaction" USING btree ("walletId", "occurredAt");

--
-- Class CloudStorageEntry as table serverpod_cloud_storage
--
CREATE TABLE "serverpod_cloud_storage" (
    "id" bigserial PRIMARY KEY,
    "storageId" text NOT NULL,
    "path" text NOT NULL,
    "addedTime" timestamp without time zone NOT NULL,
    "expiration" timestamp without time zone,
    "byteData" bytea NOT NULL,
    "verified" boolean NOT NULL,
    "contentType" text,
    "cacheControl" text,
    "contentDisposition" text,
    "contentEncoding" text,
    "customMetadata" text
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_cloud_storage_path_idx" ON "serverpod_cloud_storage" USING btree ("storageId", "path");
CREATE INDEX "serverpod_cloud_storage_expiration" ON "serverpod_cloud_storage" USING btree ("expiration");

--
-- Class CloudStorageDirectDownloadEntry as table serverpod_cloud_storage_direct_download
--
CREATE TABLE "serverpod_cloud_storage_direct_download" (
    "id" bigserial PRIMARY KEY,
    "storageId" text NOT NULL,
    "path" text NOT NULL,
    "expiration" timestamp without time zone NOT NULL,
    "authKey" text NOT NULL,
    "downloadFileName" text,
    "contentType" text
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_cloud_storage_direct_download_auth_key" ON "serverpod_cloud_storage_direct_download" USING btree ("authKey");
CREATE INDEX "serverpod_cloud_storage_direct_download_expiration" ON "serverpod_cloud_storage_direct_download" USING btree ("expiration");

--
-- Class CloudStorageDirectUploadEntry as table serverpod_cloud_storage_direct_upload
--
CREATE TABLE "serverpod_cloud_storage_direct_upload" (
    "id" bigserial PRIMARY KEY,
    "storageId" text NOT NULL,
    "path" text NOT NULL,
    "expiration" timestamp without time zone NOT NULL,
    "authKey" text NOT NULL,
    "maxFileSize" bigint NOT NULL DEFAULT 10485760,
    "contentLength" bigint,
    "preventOverwrite" boolean NOT NULL DEFAULT false,
    "contentType" text,
    "cacheControl" text,
    "contentDisposition" text,
    "contentEncoding" text,
    "customMetadata" text
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_cloud_storage_direct_upload_storage_path" ON "serverpod_cloud_storage_direct_upload" USING btree ("storageId", "path");

--
-- Class FutureCallEntry as table serverpod_future_call
--
CREATE TABLE "serverpod_future_call" (
    "id" bigserial PRIMARY KEY,
    "name" text NOT NULL,
    "time" timestamp without time zone NOT NULL,
    "serializedObject" text,
    "serverId" text NOT NULL,
    "identifier" text,
    "scheduling" json
);

-- Indexes
CREATE INDEX "serverpod_future_call_time_idx" ON "serverpod_future_call" USING btree ("time");
CREATE INDEX "serverpod_future_call_serverId_idx" ON "serverpod_future_call" USING btree ("serverId");
CREATE INDEX "serverpod_future_call_identifier_idx" ON "serverpod_future_call" USING btree ("identifier");

--
-- Class FutureCallClaimEntry as table serverpod_future_call_claim
--
CREATE TABLE "serverpod_future_call_claim" (
    "id" bigserial PRIMARY KEY,
    "futureCallId" bigint,
    "lastHeartbeatTime" timestamp without time zone NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "future_call_unique_idx" ON "serverpod_future_call_claim" USING btree ("futureCallId");

--
-- Class ServerHealthConnectionInfo as table serverpod_health_connection_info
--
CREATE TABLE "serverpod_health_connection_info" (
    "id" bigserial PRIMARY KEY,
    "serverId" text NOT NULL,
    "timestamp" timestamp without time zone NOT NULL,
    "active" bigint NOT NULL,
    "closing" bigint NOT NULL,
    "idle" bigint NOT NULL,
    "granularity" bigint NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_health_connection_info_timestamp_idx" ON "serverpod_health_connection_info" USING btree ("timestamp", "serverId", "granularity");

--
-- Class ServerHealthMetric as table serverpod_health_metric
--
CREATE TABLE "serverpod_health_metric" (
    "id" bigserial PRIMARY KEY,
    "name" text NOT NULL,
    "serverId" text NOT NULL,
    "timestamp" timestamp without time zone NOT NULL,
    "isHealthy" boolean NOT NULL,
    "value" double precision NOT NULL,
    "granularity" bigint NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_health_metric_timestamp_idx" ON "serverpod_health_metric" USING btree ("timestamp", "serverId", "name", "granularity");

--
-- Class LogEntry as table serverpod_log
--
CREATE TABLE "serverpod_log" (
    "id" bigserial PRIMARY KEY,
    "sessionLogId" bigint NOT NULL,
    "messageId" bigint,
    "reference" text,
    "serverId" text NOT NULL,
    "time" timestamp without time zone NOT NULL,
    "logLevel" bigint NOT NULL,
    "message" text NOT NULL,
    "error" text,
    "stackTrace" text,
    "order" bigint NOT NULL
);

-- Indexes
CREATE INDEX "serverpod_log_sessionLogId_idx" ON "serverpod_log" USING btree ("sessionLogId", "order");

--
-- Class MessageLogEntry as table serverpod_message_log
--
CREATE TABLE "serverpod_message_log" (
    "id" bigserial PRIMARY KEY,
    "sessionLogId" bigint NOT NULL,
    "serverId" text NOT NULL,
    "messageId" bigint NOT NULL,
    "endpoint" text NOT NULL,
    "messageName" text NOT NULL,
    "duration" double precision NOT NULL,
    "error" text,
    "stackTrace" text,
    "slow" boolean NOT NULL,
    "order" bigint NOT NULL
);

-- Indexes
CREATE INDEX "serverpod_message_log_sessionLogId_idx" ON "serverpod_message_log" USING btree ("sessionLogId", "order");

--
-- Class MethodInfo as table serverpod_method
--
CREATE TABLE "serverpod_method" (
    "id" bigserial PRIMARY KEY,
    "endpoint" text NOT NULL,
    "method" text NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_method_endpoint_method_idx" ON "serverpod_method" USING btree ("endpoint", "method");

--
-- Class DatabaseMigrationVersion as table serverpod_migrations
--
CREATE TABLE "serverpod_migrations" (
    "id" bigserial PRIMARY KEY,
    "module" text NOT NULL,
    "version" text NOT NULL,
    "timestamp" timestamp without time zone
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_migrations_ids" ON "serverpod_migrations" USING btree ("module");

--
-- Class QueryLogEntry as table serverpod_query_log
--
CREATE TABLE "serverpod_query_log" (
    "id" bigserial PRIMARY KEY,
    "serverId" text NOT NULL,
    "sessionLogId" bigint NOT NULL,
    "messageId" bigint,
    "query" text NOT NULL,
    "duration" double precision NOT NULL,
    "numRows" bigint,
    "error" text,
    "stackTrace" text,
    "slow" boolean NOT NULL,
    "order" bigint NOT NULL
);

-- Indexes
CREATE INDEX "serverpod_query_log_sessionLogId_idx" ON "serverpod_query_log" USING btree ("sessionLogId", "order");

--
-- Class ReadWriteTestEntry as table serverpod_readwrite_test
--
CREATE TABLE "serverpod_readwrite_test" (
    "id" bigserial PRIMARY KEY,
    "number" bigint NOT NULL
);

--
-- Class RuntimeSettings as table serverpod_runtime_settings
--
CREATE TABLE "serverpod_runtime_settings" (
    "id" bigserial PRIMARY KEY,
    "logSettings" json NOT NULL,
    "logSettingsOverrides" json NOT NULL,
    "logServiceCalls" boolean NOT NULL,
    "logMalformedCalls" boolean NOT NULL
);

--
-- Class SessionLogEntry as table serverpod_session_log
--
CREATE TABLE "serverpod_session_log" (
    "id" bigserial PRIMARY KEY,
    "serverId" text NOT NULL,
    "time" timestamp without time zone NOT NULL,
    "module" text,
    "endpoint" text,
    "method" text,
    "duration" double precision,
    "numQueries" bigint,
    "slow" boolean,
    "error" text,
    "stackTrace" text,
    "authenticatedUserId" bigint,
    "userId" text,
    "isOpen" boolean,
    "touched" timestamp without time zone NOT NULL
);

-- Indexes
CREATE INDEX "serverpod_session_log_serverid_idx" ON "serverpod_session_log" USING btree ("serverId");
CREATE INDEX "serverpod_session_log_time_idx" ON "serverpod_session_log" USING btree ("time");
CREATE INDEX "serverpod_session_log_touched_idx" ON "serverpod_session_log" USING btree ("touched");
CREATE INDEX "serverpod_session_log_isopen_idx" ON "serverpod_session_log" USING btree ("isOpen");

--
-- Class AnonymousAccount as table serverpod_auth_idp_anonymous_account
--
CREATE TABLE "serverpod_auth_idp_anonymous_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL
);

--
-- Class AppleAccount as table serverpod_auth_idp_apple_account
--
CREATE TABLE "serverpod_auth_idp_apple_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userIdentifier" text NOT NULL,
    "refreshToken" text NOT NULL,
    "refreshTokenRequestedWithBundleIdentifier" boolean NOT NULL,
    "lastRefreshedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "authUserId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "email" text,
    "isEmailVerified" boolean,
    "isPrivateEmail" boolean,
    "firstName" text,
    "lastName" text
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_apple_account_identifier" ON "serverpod_auth_idp_apple_account" USING btree ("userIdentifier");

--
-- Class EmailAccount as table serverpod_auth_idp_email_account
--
CREATE TABLE "serverpod_auth_idp_email_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "email" text NOT NULL,
    "passwordHash" text NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_idp_email_account_email" ON "serverpod_auth_idp_email_account" USING btree ("email");

--
-- Class EmailAccountOtpLoginRequest as table serverpod_auth_idp_email_account_otp_login_request
--
CREATE TABLE "serverpod_auth_idp_email_account_otp_login_request" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "email" text NOT NULL,
    "challengeId" uuid NOT NULL,
    "completeChallengeId" uuid
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_idp_email_account_otp_login_request_email" ON "serverpod_auth_idp_email_account_otp_login_request" USING btree ("email");

--
-- Class EmailAccountPasswordResetRequest as table serverpod_auth_idp_email_account_password_reset_request
--
CREATE TABLE "serverpod_auth_idp_email_account_password_reset_request" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "emailAccountId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "challengeId" uuid NOT NULL,
    "setPasswordChallengeId" uuid
);

--
-- Class EmailAccountRequest as table serverpod_auth_idp_email_account_request
--
CREATE TABLE "serverpod_auth_idp_email_account_request" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "email" text NOT NULL,
    "challengeId" uuid NOT NULL,
    "createAccountChallengeId" uuid
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_idp_email_account_request_email" ON "serverpod_auth_idp_email_account_request" USING btree ("email");

--
-- Class FacebookAccount as table serverpod_auth_idp_facebook_account
--
CREATE TABLE "serverpod_auth_idp_facebook_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "userIdentifier" text NOT NULL,
    "email" text,
    "fullName" text,
    "firstName" text,
    "lastName" text
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_facebook_account_user_identifier" ON "serverpod_auth_idp_facebook_account" USING btree ("userIdentifier");

--
-- Class FirebaseAccount as table serverpod_auth_idp_firebase_account
--
CREATE TABLE "serverpod_auth_idp_firebase_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "created" timestamp without time zone NOT NULL,
    "email" text,
    "phone" text,
    "userIdentifier" text NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_firebase_account_user_identifier" ON "serverpod_auth_idp_firebase_account" USING btree ("userIdentifier");

--
-- Class GitHubAccount as table serverpod_auth_idp_github_account
--
CREATE TABLE "serverpod_auth_idp_github_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "userIdentifier" text NOT NULL,
    "email" text,
    "created" timestamp without time zone NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_github_account_user_identifier" ON "serverpod_auth_idp_github_account" USING btree ("userIdentifier");

--
-- Class GoogleAccount as table serverpod_auth_idp_google_account
--
CREATE TABLE "serverpod_auth_idp_google_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "created" timestamp without time zone NOT NULL,
    "email" text NOT NULL,
    "userIdentifier" text NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_google_account_user_identifier" ON "serverpod_auth_idp_google_account" USING btree ("userIdentifier");

--
-- Class MicrosoftAccount as table serverpod_auth_idp_microsoft_account
--
CREATE TABLE "serverpod_auth_idp_microsoft_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "userIdentifier" text NOT NULL,
    "email" text,
    "created" timestamp without time zone NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_microsoft_account_user_identifier" ON "serverpod_auth_idp_microsoft_account" USING btree ("userIdentifier");

--
-- Class PasskeyAccount as table serverpod_auth_idp_passkey_account
--
CREATE TABLE "serverpod_auth_idp_passkey_account" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL,
    "keyId" bytea NOT NULL,
    "keyIdBase64" text NOT NULL,
    "clientDataJSON" bytea NOT NULL,
    "attestationObject" bytea NOT NULL,
    "originalChallenge" bytea NOT NULL
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_idp_passkey_account_key_id_base64" ON "serverpod_auth_idp_passkey_account" USING btree ("keyIdBase64");

--
-- Class PasskeyChallenge as table serverpod_auth_idp_passkey_challenge
--
CREATE TABLE "serverpod_auth_idp_passkey_challenge" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "createdAt" timestamp without time zone NOT NULL,
    "challenge" bytea NOT NULL
);

--
-- Class RateLimitedRequestAttempt as table serverpod_auth_idp_rate_limited_request_attempt
--
CREATE TABLE "serverpod_auth_idp_rate_limited_request_attempt" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "domain" text NOT NULL,
    "source" text NOT NULL,
    "key" text NOT NULL,
    "ipAddress" text,
    "attemptedAt" timestamp without time zone NOT NULL,
    "extraData" json
);

-- Indexes
CREATE INDEX "serverpod_auth_idp_rate_limited_request_attempt_composite" ON "serverpod_auth_idp_rate_limited_request_attempt" USING btree ("domain", "source", "key", "attemptedAt");

--
-- Class SecretChallenge as table serverpod_auth_idp_secret_challenge
--
CREATE TABLE "serverpod_auth_idp_secret_challenge" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "challengeCodeHash" text NOT NULL
);

--
-- Class RefreshToken as table serverpod_auth_core_jwt_refresh_token
--
CREATE TABLE "serverpod_auth_core_jwt_refresh_token" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "scopeNames" json NOT NULL,
    "extraClaims" text,
    "method" text NOT NULL,
    "fixedSecret" bytea NOT NULL,
    "rotatingSecretHash" text NOT NULL,
    "lastUpdatedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Indexes
CREATE INDEX "serverpod_auth_core_jwt_refresh_token_last_updated_at" ON "serverpod_auth_core_jwt_refresh_token" USING btree ("lastUpdatedAt");

--
-- Class UserProfile as table serverpod_auth_core_profile
--
CREATE TABLE "serverpod_auth_core_profile" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "userName" text,
    "fullName" text,
    "email" text,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "imageId" uuid
);

-- Indexes
CREATE UNIQUE INDEX "serverpod_auth_profile_user_profile_email_auth_user_id" ON "serverpod_auth_core_profile" USING btree ("authUserId");

--
-- Class UserProfileImage as table serverpod_auth_core_profile_image
--
CREATE TABLE "serverpod_auth_core_profile_image" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "userProfileId" uuid NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "storageId" text NOT NULL,
    "path" text NOT NULL,
    "url" text NOT NULL
);

--
-- Class ServerSideSession as table serverpod_auth_core_session
--
CREATE TABLE "serverpod_auth_core_session" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "authUserId" uuid NOT NULL,
    "scopeNames" json NOT NULL,
    "createdAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "lastUsedAt" timestamp without time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "expiresAt" timestamp without time zone,
    "expireAfterUnusedFor" bigint,
    "sessionKeyHash" bytea NOT NULL,
    "sessionKeySalt" bytea NOT NULL,
    "method" text NOT NULL
);

--
-- Class AuthUser as table serverpod_auth_core_user
--
CREATE TABLE "serverpod_auth_core_user" (
    "id" uuid PRIMARY KEY DEFAULT gen_random_uuid_v7(),
    "createdAt" timestamp without time zone NOT NULL,
    "scopeNames" json NOT NULL,
    "blocked" boolean NOT NULL
);

--
-- Foreign relations for "account" table
--
ALTER TABLE ONLY "account"
    ADD CONSTRAINT "account_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "account"
    ADD CONSTRAINT "account_fk_1"
    FOREIGN KEY("institutionId")
    REFERENCES "institution"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "account"
    ADD CONSTRAINT "account_fk_2"
    FOREIGN KEY("plaidConnectionId")
    REFERENCES "plaid_connection"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "account"
    ADD CONSTRAINT "account_fk_3"
    FOREIGN KEY("ledgerAccountId")
    REFERENCES "ledger_account"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION;

--
-- Foreign relations for "account_valuation" table
--
ALTER TABLE ONLY "account_valuation"
    ADD CONSTRAINT "account_valuation_fk_0"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_access_token" table
--
ALTER TABLE ONLY "agent_access_token"
    ADD CONSTRAINT "agent_access_token_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_conversation" table
--
ALTER TABLE ONLY "agent_conversation"
    ADD CONSTRAINT "agent_conversation_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "agent_conversation"
    ADD CONSTRAINT "agent_conversation_fk_1"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_message" table
--
ALTER TABLE ONLY "agent_message"
    ADD CONSTRAINT "agent_message_fk_0"
    FOREIGN KEY("conversationId")
    REFERENCES "agent_conversation"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_oauth_grant" table
--
ALTER TABLE ONLY "agent_oauth_grant"
    ADD CONSTRAINT "agent_oauth_grant_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_proposal" table
--
ALTER TABLE ONLY "agent_proposal"
    ADD CONSTRAINT "agent_proposal_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "agent_proposal"
    ADD CONSTRAINT "agent_proposal_fk_1"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "agent_proposal"
    ADD CONSTRAINT "agent_proposal_fk_2"
    FOREIGN KEY("conversationId")
    REFERENCES "agent_conversation"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_provider_settings" table
--
ALTER TABLE ONLY "agent_provider_settings"
    ADD CONSTRAINT "agent_provider_settings_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_usage_record" table
--
ALTER TABLE ONLY "agent_usage_record"
    ADD CONSTRAINT "agent_usage_record_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "agent_usage_record"
    ADD CONSTRAINT "agent_usage_record_fk_1"
    FOREIGN KEY("conversationId")
    REFERENCES "agent_conversation"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "agent_usage_reservation" table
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
-- Foreign relations for "agent_view" table
--
ALTER TABLE ONLY "agent_view"
    ADD CONSTRAINT "agent_view_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "agent_view"
    ADD CONSTRAINT "agent_view_fk_1"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "audit_event" table
--
ALTER TABLE ONLY "audit_event"
    ADD CONSTRAINT "audit_event_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "budget_template" table
--
ALTER TABLE ONLY "budget_template"
    ADD CONSTRAINT "budget_template_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "budget_template_line" table
--
ALTER TABLE ONLY "budget_template_line"
    ADD CONSTRAINT "budget_template_line_fk_0"
    FOREIGN KEY("templateId")
    REFERENCES "budget_template"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "budget_template_line"
    ADD CONSTRAINT "budget_template_line_fk_1"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "category" table
--
ALTER TABLE ONLY "category"
    ADD CONSTRAINT "category_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "contact" table
--
ALTER TABLE ONLY "contact"
    ADD CONSTRAINT "contact_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "data_import" table
--
ALTER TABLE ONLY "data_import"
    ADD CONSTRAINT "data_import_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "data_import_blob" table
--
ALTER TABLE ONLY "data_import_blob"
    ADD CONSTRAINT "data_import_blob_fk_0"
    FOREIGN KEY("dataImportId")
    REFERENCES "data_import"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "data_import_link" table
--
ALTER TABLE ONLY "data_import_link"
    ADD CONSTRAINT "data_import_link_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "document_link" table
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
-- Foreign relations for "entitlement" table
--
ALTER TABLE ONLY "entitlement"
    ADD CONSTRAINT "entitlement_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "entity" table
--
ALTER TABLE ONLY "entity"
    ADD CONSTRAINT "entity_fk_0"
    FOREIGN KEY("ownerId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE RESTRICT
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "entity"
    ADD CONSTRAINT "entity_fk_1"
    FOREIGN KEY("linkedPersonalEntityId")
    REFERENCES "entity"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "entity_invite" table
--
ALTER TABLE ONLY "entity_invite"
    ADD CONSTRAINT "entity_invite_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "entity_invite"
    ADD CONSTRAINT "entity_invite_fk_1"
    FOREIGN KEY("invitedById")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "entity_invite"
    ADD CONSTRAINT "entity_invite_fk_2"
    FOREIGN KEY("acceptedById")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "entity_member" table
--
ALTER TABLE ONLY "entity_member"
    ADD CONSTRAINT "entity_member_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "entity_member"
    ADD CONSTRAINT "entity_member_fk_1"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "entity_member"
    ADD CONSTRAINT "entity_member_fk_2"
    FOREIGN KEY("invitedById")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "envelope" table
--
ALTER TABLE ONLY "envelope"
    ADD CONSTRAINT "envelope_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "envelope"
    ADD CONSTRAINT "envelope_fk_1"
    FOREIGN KEY("categoryId")
    REFERENCES "category"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "envelope"
    ADD CONSTRAINT "envelope_fk_2"
    FOREIGN KEY("defaultLedgerAccountId")
    REFERENCES "ledger_account"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "envelope_goal" table
--
ALTER TABLE ONLY "envelope_goal"
    ADD CONSTRAINT "envelope_goal_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "envelope_goal"
    ADD CONSTRAINT "envelope_goal_fk_1"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "imagined_scenario" table
--
ALTER TABLE ONLY "imagined_scenario"
    ADD CONSTRAINT "imagined_scenario_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "institution_location" table
--
ALTER TABLE ONLY "institution_location"
    ADD CONSTRAINT "institution_location_fk_0"
    FOREIGN KEY("institutionId")
    REFERENCES "institution"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "invoice" table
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
-- Foreign relations for "invoice_delivery" table
--
ALTER TABLE ONLY "invoice_delivery"
    ADD CONSTRAINT "invoice_delivery_fk_0"
    FOREIGN KEY("invoiceId")
    REFERENCES "invoice"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "invoice_line" table
--
ALTER TABLE ONLY "invoice_line"
    ADD CONSTRAINT "invoice_line_fk_0"
    FOREIGN KEY("invoiceId")
    REFERENCES "invoice"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "invoice_payment" table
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
-- Foreign relations for "invoice_profile" table
--
ALTER TABLE ONLY "invoice_profile"
    ADD CONSTRAINT "invoice_profile_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "journal" table
--
ALTER TABLE ONLY "journal"
    ADD CONSTRAINT "journal_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "journal"
    ADD CONSTRAINT "journal_fk_1"
    FOREIGN KEY("reversalOfJournalId")
    REFERENCES "journal"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION;

--
-- Foreign relations for "journal_line" table
--
ALTER TABLE ONLY "journal_line"
    ADD CONSTRAINT "journal_line_fk_0"
    FOREIGN KEY("journalId")
    REFERENCES "journal"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "journal_line"
    ADD CONSTRAINT "journal_line_fk_1"
    FOREIGN KEY("ledgerAccountId")
    REFERENCES "ledger_account"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION;

--
-- Foreign relations for "ledger_account" table
--
ALTER TABLE ONLY "ledger_account"
    ADD CONSTRAINT "ledger_account_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "ledger_period_lock" table
--
ALTER TABLE ONLY "ledger_period_lock"
    ADD CONSTRAINT "ledger_period_lock_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "life_goal" table
--
ALTER TABLE ONLY "life_goal"
    ADD CONSTRAINT "life_goal_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "life_goal"
    ADD CONSTRAINT "life_goal_fk_1"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "life_preference" table
--
ALTER TABLE ONLY "life_preference"
    ADD CONSTRAINT "life_preference_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "monthly_allocation" table
--
ALTER TABLE ONLY "monthly_allocation"
    ADD CONSTRAINT "monthly_allocation_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "monthly_allocation"
    ADD CONSTRAINT "monthly_allocation_fk_1"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "notice" table
--
ALTER TABLE ONLY "notice"
    ADD CONSTRAINT "notice_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "payee" table
--
ALTER TABLE ONLY "payee"
    ADD CONSTRAINT "payee_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "plaid_connection" table
--
ALTER TABLE ONLY "plaid_connection"
    ADD CONSTRAINT "plaid_connection_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "project_draft" table
--
ALTER TABLE ONLY "project_draft"
    ADD CONSTRAINT "project_draft_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "project_draft"
    ADD CONSTRAINT "project_draft_fk_1"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "purchase_decision" table
--
ALTER TABLE ONLY "purchase_decision"
    ADD CONSTRAINT "purchase_decision_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "purchase_decision"
    ADD CONSTRAINT "purchase_decision_fk_1"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "purchase_decision"
    ADD CONSTRAINT "purchase_decision_fk_2"
    FOREIGN KEY("projectId")
    REFERENCES "project_draft"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "purchase_reference" table
--
ALTER TABLE ONLY "purchase_reference"
    ADD CONSTRAINT "purchase_reference_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "purchase_reference"
    ADD CONSTRAINT "purchase_reference_fk_1"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "receipt_attachment" table
--
ALTER TABLE ONLY "receipt_attachment"
    ADD CONSTRAINT "receipt_attachment_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "receipt_attachment"
    ADD CONSTRAINT "receipt_attachment_fk_1"
    FOREIGN KEY("journalId")
    REFERENCES "journal"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "recurring_transaction" table
--
ALTER TABLE ONLY "recurring_transaction"
    ADD CONSTRAINT "recurring_transaction_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "recurring_transaction"
    ADD CONSTRAINT "recurring_transaction_fk_1"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "recurring_transaction"
    ADD CONSTRAINT "recurring_transaction_fk_2"
    FOREIGN KEY("payeeId")
    REFERENCES "payee"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "recurring_transaction"
    ADD CONSTRAINT "recurring_transaction_fk_3"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "solana_billing_challenge" table
--
ALTER TABLE ONLY "solana_billing_challenge"
    ADD CONSTRAINT "solana_billing_challenge_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "stripe_customer" table
--
ALTER TABLE ONLY "stripe_customer"
    ADD CONSTRAINT "stripe_customer_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "tax_profile" table
--
ALTER TABLE ONLY "tax_profile"
    ADD CONSTRAINT "tax_profile_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "transaction" table
--
ALTER TABLE ONLY "transaction"
    ADD CONSTRAINT "transaction_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction"
    ADD CONSTRAINT "transaction_fk_1"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction"
    ADD CONSTRAINT "transaction_fk_2"
    FOREIGN KEY("payeeId")
    REFERENCES "payee"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction"
    ADD CONSTRAINT "transaction_fk_3"
    FOREIGN KEY("recurringTransactionId")
    REFERENCES "recurring_transaction"("id")
    ON DELETE SET NULL
    ON UPDATE NO ACTION;

--
-- Foreign relations for "transaction_line" table
--
ALTER TABLE ONLY "transaction_line"
    ADD CONSTRAINT "transaction_line_fk_0"
    FOREIGN KEY("transactionId")
    REFERENCES "transaction"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction_line"
    ADD CONSTRAINT "transaction_line_fk_1"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction_line"
    ADD CONSTRAINT "transaction_line_fk_2"
    FOREIGN KEY("ledgerAccountId")
    REFERENCES "ledger_account"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION;

--
-- Foreign relations for "transaction_rule" table
--
ALTER TABLE ONLY "transaction_rule"
    ADD CONSTRAINT "transaction_rule_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction_rule"
    ADD CONSTRAINT "transaction_rule_fk_1"
    FOREIGN KEY("payeeId")
    REFERENCES "payee"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transaction_rule"
    ADD CONSTRAINT "transaction_rule_fk_2"
    FOREIGN KEY("envelopeId")
    REFERENCES "envelope"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "transfer" table
--
ALTER TABLE ONLY "transfer"
    ADD CONSTRAINT "transfer_fk_0"
    FOREIGN KEY("fromTransactionId")
    REFERENCES "transaction"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "transfer"
    ADD CONSTRAINT "transfer_fk_1"
    FOREIGN KEY("toTransactionId")
    REFERENCES "transaction"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "user_settings" table
--
ALTER TABLE ONLY "user_settings"
    ADD CONSTRAINT "user_settings_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "wallet" table
--
ALTER TABLE ONLY "wallet"
    ADD CONSTRAINT "wallet_fk_0"
    FOREIGN KEY("entityId")
    REFERENCES "entity"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "wallet"
    ADD CONSTRAINT "wallet_fk_1"
    FOREIGN KEY("accountId")
    REFERENCES "account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "wallet_holding" table
--
ALTER TABLE ONLY "wallet_holding"
    ADD CONSTRAINT "wallet_holding_fk_0"
    FOREIGN KEY("walletId")
    REFERENCES "wallet"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "wallet_network_state" table
--
ALTER TABLE ONLY "wallet_network_state"
    ADD CONSTRAINT "wallet_network_state_fk_0"
    FOREIGN KEY("walletId")
    REFERENCES "wallet"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "wallet_preview_rate_window" table
--
ALTER TABLE ONLY "wallet_preview_rate_window"
    ADD CONSTRAINT "wallet_preview_rate_window_fk_0"
    FOREIGN KEY("userId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "wallet_transaction" table
--
ALTER TABLE ONLY "wallet_transaction"
    ADD CONSTRAINT "wallet_transaction_fk_0"
    FOREIGN KEY("walletId")
    REFERENCES "wallet"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_future_call_claim" table
--
ALTER TABLE ONLY "serverpod_future_call_claim"
    ADD CONSTRAINT "serverpod_future_call_claim_fk_0"
    FOREIGN KEY("futureCallId")
    REFERENCES "serverpod_future_call"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_log" table
--
ALTER TABLE ONLY "serverpod_log"
    ADD CONSTRAINT "serverpod_log_fk_0"
    FOREIGN KEY("sessionLogId")
    REFERENCES "serverpod_session_log"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_message_log" table
--
ALTER TABLE ONLY "serverpod_message_log"
    ADD CONSTRAINT "serverpod_message_log_fk_0"
    FOREIGN KEY("sessionLogId")
    REFERENCES "serverpod_session_log"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_query_log" table
--
ALTER TABLE ONLY "serverpod_query_log"
    ADD CONSTRAINT "serverpod_query_log_fk_0"
    FOREIGN KEY("sessionLogId")
    REFERENCES "serverpod_session_log"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_anonymous_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_anonymous_account"
    ADD CONSTRAINT "serverpod_auth_idp_anonymous_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_apple_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_apple_account"
    ADD CONSTRAINT "serverpod_auth_idp_apple_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_email_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_email_account"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_email_account_otp_login_request" table
--
ALTER TABLE ONLY "serverpod_auth_idp_email_account_otp_login_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_otp_login_request_fk_0"
    FOREIGN KEY("challengeId")
    REFERENCES "serverpod_auth_idp_secret_challenge"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "serverpod_auth_idp_email_account_otp_login_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_otp_login_request_fk_1"
    FOREIGN KEY("completeChallengeId")
    REFERENCES "serverpod_auth_idp_secret_challenge"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_email_account_password_reset_request" table
--
ALTER TABLE ONLY "serverpod_auth_idp_email_account_password_reset_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_password_reset_request_fk_0"
    FOREIGN KEY("emailAccountId")
    REFERENCES "serverpod_auth_idp_email_account"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "serverpod_auth_idp_email_account_password_reset_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_password_reset_request_fk_1"
    FOREIGN KEY("challengeId")
    REFERENCES "serverpod_auth_idp_secret_challenge"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "serverpod_auth_idp_email_account_password_reset_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_password_reset_request_fk_2"
    FOREIGN KEY("setPasswordChallengeId")
    REFERENCES "serverpod_auth_idp_secret_challenge"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_email_account_request" table
--
ALTER TABLE ONLY "serverpod_auth_idp_email_account_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_request_fk_0"
    FOREIGN KEY("challengeId")
    REFERENCES "serverpod_auth_idp_secret_challenge"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "serverpod_auth_idp_email_account_request"
    ADD CONSTRAINT "serverpod_auth_idp_email_account_request_fk_1"
    FOREIGN KEY("createAccountChallengeId")
    REFERENCES "serverpod_auth_idp_secret_challenge"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_facebook_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_facebook_account"
    ADD CONSTRAINT "serverpod_auth_idp_facebook_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_firebase_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_firebase_account"
    ADD CONSTRAINT "serverpod_auth_idp_firebase_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_github_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_github_account"
    ADD CONSTRAINT "serverpod_auth_idp_github_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_google_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_google_account"
    ADD CONSTRAINT "serverpod_auth_idp_google_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_microsoft_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_microsoft_account"
    ADD CONSTRAINT "serverpod_auth_idp_microsoft_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_idp_passkey_account" table
--
ALTER TABLE ONLY "serverpod_auth_idp_passkey_account"
    ADD CONSTRAINT "serverpod_auth_idp_passkey_account_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_core_jwt_refresh_token" table
--
ALTER TABLE ONLY "serverpod_auth_core_jwt_refresh_token"
    ADD CONSTRAINT "serverpod_auth_core_jwt_refresh_token_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_core_profile" table
--
ALTER TABLE ONLY "serverpod_auth_core_profile"
    ADD CONSTRAINT "serverpod_auth_core_profile_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;
ALTER TABLE ONLY "serverpod_auth_core_profile"
    ADD CONSTRAINT "serverpod_auth_core_profile_fk_1"
    FOREIGN KEY("imageId")
    REFERENCES "serverpod_auth_core_profile_image"("id")
    ON DELETE NO ACTION
    ON UPDATE NO ACTION
    DEFERRABLE INITIALLY DEFERRED;

--
-- Foreign relations for "serverpod_auth_core_profile_image" table
--
ALTER TABLE ONLY "serverpod_auth_core_profile_image"
    ADD CONSTRAINT "serverpod_auth_core_profile_image_fk_0"
    FOREIGN KEY("userProfileId")
    REFERENCES "serverpod_auth_core_profile"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;

--
-- Foreign relations for "serverpod_auth_core_session" table
--
ALTER TABLE ONLY "serverpod_auth_core_session"
    ADD CONSTRAINT "serverpod_auth_core_session_fk_0"
    FOREIGN KEY("authUserId")
    REFERENCES "serverpod_auth_core_user"("id")
    ON DELETE CASCADE
    ON UPDATE NO ACTION;


--
-- MIGRATION VERSION FOR openbudget
--
INSERT INTO "serverpod_migrations" ("module", "version", "timestamp")
    VALUES ('openbudget', '20261213125025631-planned-purchases', now())
    ON CONFLICT ("module")
    DO UPDATE SET "version" = '20261213125025631-planned-purchases', "timestamp" = now();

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
