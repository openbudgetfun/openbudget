-- Reviewed logical boundary at 707c4b5. Every public application table must be
-- accounted for, including empty ones. Never select values from denied tables.
-- u=UUID, t=text, b=boolean, i=bigint, d=UTC timestamp without zone, j=json. ?=nullable.
CREATE TEMP TABLE inventory (
 kind text PRIMARY KEY, target text UNIQUE, columns_spec text, disposition text NOT NULL
);
INSERT INTO inventory(kind,target,columns_spec,disposition) SELECT k,t,'id:u '||cols,'convert'
FROM (VALUES
 ('agent_proposal','proposal','userId:u entityId:u conversationId:u? kind:t payloadJson:t summary:t status:t rulesVersion:t? createdAt:d resolvedAt:d?'),
 ('audit_event','audit','entityId:u actorId:u action:t subjectType:t? subjectId:u? payloadJson:t createdAt:d'),
 ('contact','contact','entityId:u name:t email:t? phone:t? taxNumber:t? addressLines:t? city:t? region:t? postalCode:t? countryCode:t? isCustomer:b isSupplier:b sourceId:t? archivedAt:d? createdAt:d updatedAt:d'),
 ('data_import','import','entityId:u userId:u source:t status:t fileNames:j summary:j? progress:j? error:t? createdAt:d updatedAt:d appliedAt:d?'),
 ('data_import_link','importLink','entityId:u scope:t kind:t sourceId:t targetId:u? dataImportId:u createdAt:d'),
 ('document_link','documentLink','entityId:u documentId:u transactionId:u? accountId:u? suggested:b createdAt:d'),
 ('imagined_scenario','scenario','entityId:u title:t ideaId:t? requestJson:t takeHomeMonthlyMinor:i leftOverMonthlyMinor:i currencyCode:t createdAt:d updatedAt:d'),
 ('invoice','invoice','entityId:u contactId:u? status:t number:t? reference:t? currencyCode:t issueDate:d supplyDate:d? dueDate:d taxInclusive:b taxRounding:t taxRegistered:b subtotalMinor:i taxMinor:i totalMinor:i paidMinor:i taxInTaxCurrencyMinor:i? taxCurrencyRate:t? taxCurrencyRateDate:d? customerName:t? customerEmail:t? customerAddress:t? customerTaxNumber:t? notes:t? supplierName:t? supplierAddress:t? supplierTaxNumber:t? remindersEnabled:b remindersSent:i lastReminderAt:d? publicToken:t? pdfPath:t? pdfSha256:t? source:t sourceId:t? issuedAt:d? firstSentAt:d? voidedAt:d? voidReason:t? createdAt:d updatedAt:d'),
 ('invoice_delivery','invoice.delivery','invoiceId:u kind:t toEmail:t? subject:t? succeeded:b failure:t? pdfSha256:t? createdAt:d'),
 ('invoice_line','invoice.line','invoiceId:u position:i description:t quantityThousandths:i unitPriceMinor:i discountBasisPoints:i taxKind:t taxRateBasisPoints:i netMinor:i taxMinor:i grossMinor:i'),
 ('invoice_payment','invoice.payment','invoiceId:u amountMinor:i paidOn:d transactionId:u? note:t? createdAt:d'),
 ('invoice_profile','invoiceProfile','entityId:u tradingName:t legalName:t? address:t? email:t? phone:t? website:t? taxRegistered:b taxNumber:t? companyNumber:t? paymentDetails:t? footer:t? accentColor:t logoPath:t? logoMimeType:t? logoToken:t? paymentTermsDays:i defaultTaxRateBasisPoints:i taxRounding:t numberPrefix:t numberWidth:i nextNumber:i remindersEnabled:b createdAt:d updatedAt:d'),
 ('notice','notice','entityId:u kind:t status:t issuer:t reference:t? currencyCode:t fullAmountMinor:i issuedOn:d offenceOn:d? stages:j deadlines:j appealTo:t? steps:j? paidMinor:i? paidOn:d? remindByEmail:b lastRemindedOn:d? note:t? createdAt:d updatedAt:d'),
 ('receipt_attachment','receipt','entityId:u journalId:u? fileName:t mimeType:t sizeBytes:i expiresAt:d? inboxUpload:b inboxKeptAt:d? digest:t? storagePath:t? optimized:b originalSizeBytes:i? review:j? title:t? pageCount:i? readDate:d? read:b createdAt:d'),
 ('tax_profile','taxProfile','entityId:u profileJson:t createdAt:d updatedAt:d'),
 ('transaction_rule','rule','entityId:u payeeId:u envelopeId:u enabled:b createdAt:d'),
 ('account_valuation','valuation','accountId:u valuationDate:d valueMinor:i source:t note:t? createdAt:d updatedAt:d'),
 ('user_settings','settings','userId:u reportingCurrencyCode:t privateGuide:b updatedAt:d'),
 ('fx_rate','catalog.rate','rateDate:d currencyCode:t rate:t provider:t fetchedAt:d'),
 ('institution','catalog.bank','slug:t name:t website:t? plaidInstitutionId:t? isDigitalBank:b createdAt:d'),
 ('institution_location','catalog.region','institutionId:u locationCode:t isPopular:b popularityRank:i? createdAt:d'),
 ('agent_usage_record','usageHistory','userId:u conversationId:u? provider:t model:t promptTokens:i cachedTokens:i completionTokens:i costMicroUsd:i createdAt:d allowancePeriodStart:d? allowancePeriodEnd:d?'),
 ('wallet','wallet','entityId:u accountId:u network:t address:t scanNetworks:j? descriptorCiphertext:t? descriptorNonce:t? label:t? lastSignature:t? syncStatus:t lastSyncedAt:d? lastSyncError:t? createdAt:d updatedAt:d'),
 ('wallet_holding','wallet.holding','walletId:u network:t assetId:t position:t symbol:t? name:t? tokenProgram:t? decimals:i quantityRaw:t isNft:b spamVerdict:t priceCurrencyCode:t? unitPrice:t? valueMinor:i? priceSource:t? priceQuality:t priceConfidence:t? priceAsOf:d? costBasisMinor:i? realizedPnlMinor:i? pnlAsOf:d? metadataJson:t? updatedAt:d'),
 ('wallet_transaction','wallet.transaction','walletId:u network:t signature:t slot:i occurredAt:d? description:t txType:t source:t interpretationConfidence:t? programsJson:t? nativeTransfersJson:t? tokenTransfersJson:t? pnlCurrencyCode:t? costBasisMinor:i? proceedsMinor:i? realizedPnlMinor:i? category:t? tags:j? memo:t? rawJson:t? createdAt:d updatedAt:d'),
 ('entity','book','ownerId:u name:t kind:t countryCode:t baseCurrencyCode:t timeZone:t accountingMode:t fiscalYearEndMonth:i fiscalYearEndDay:i includeInNetWorth:b linkedPersonalEntityId:u? sortOrder:i archivedAt:d? createdAt:d updatedAt:d'),
 ('entity_member','membership','entityId:u userId:u role:t invitedById:u? createdAt:d updatedAt:d'),
 ('category','category','entityId:u name:t sortOrder:i isHidden:b createdAt:d updatedAt:d'),
 ('envelope','envelope','entityId:u categoryId:u name:t sortOrder:i note:t? taxCategoryCode:t? defaultLedgerAccountId:u? isHidden:b createdAt:d updatedAt:d'),
 ('envelope_goal','envelopeGoal','entityId:u envelopeId:u kind:t amountMinor:i targetDate:d? createdAt:d updatedAt:d'),
 ('life_goal','lifeGoal','entityId:u envelopeId:u? kind:t title:t targetMinor:i currencyCode:t targetDate:d answersJson:t growthBps:i createdAt:d updatedAt:d'),
 ('life_preference','preference','entityId:u topic:t statement:t importance:i questionKey:t? createdAt:d updatedAt:d'),
 ('monthly_allocation','allocation','entityId:u envelopeId:u month:i allocatedMinor:i createdAt:d updatedAt:d'),
 ('budget_template','template','entityId:u name:t createdAt:d updatedAt:d'),
 ('budget_template_line','template.line','templateId:u envelopeId:u allocatedMinor:i'),
 ('account','account','entityId:u name:t kind:t currencyCode:t balanceSource:t balanceMinor:i onBudget:b institutionId:u? plaidConnectionId:u? plaidAccountId:t? reportedBalanceMinor:i? reportedBalanceAt:d? ledgerAccountId:u? reconciledThroughDate:d? note:t? sortOrder:i closedAt:d? createdAt:d updatedAt:d'),
 ('project_draft','project','userId:u entityId:u title:t planJson:t revision:i updatedAt:d'),
 ('payee','payee','entityId:u name:t createdAt:d'),
 ('transaction','transaction','entityId:u accountId:u date:d amountMinor:i baseAmountMinor:i fxRate:t fxRateDate:d fxRateSource:t kind:t status:t flag:t? payeeId:u? description:t memo:t? externalId:t? recurringTransactionId:u? revision:i createdAt:d updatedAt:d'),
 ('transaction_line','transaction.line','transactionId:u amountMinor:i baseAmountMinor:i envelopeId:u? ledgerAccountId:u? taxCategoryCode:t? businessUsePercent:i? salesTaxMinor:i? memo:t? sortOrder:i'),
 ('transfer','transaction.transfer','fromTransactionId:u toTransactionId:u createdAt:d'),
 ('recurring_transaction','recurringTransaction','entityId:u accountId:u payeeId:u? envelopeId:u? description:t memo:t? amountMinor:i frequency:t nextDate:d endDate:d? isActive:b createdAt:d updatedAt:d'),
 ('ledger_account','chart','entityId:u code:t name:t type:t systemRole:t? currencyCode:t? taxCategoryCode:t? archivedAt:d? createdAt:d'),
 ('ledger_period_lock','lock','entityId:u lockDate:d setBy:u setAt:d'),
 ('journal','journal','entityId:u date:d reference:t narration:t? status:t source:t sourceTransactionId:u? sourceRevision:i? postedAt:d? postedBy:u? reversalOfJournalId:u? createdAt:d'),
 ('journal_line','journal.line','journalId:u ledgerAccountId:u description:t? lineNumber:i debitMinor:i creditMinor:i currencyCode:t baseDebitMinor:i baseCreditMinor:i fxRate:t fxRateDate:d fxRateSource:t taxCode:t?'),
 ('agent_view','view','userId:u entityId:u? title:t source:t dataJson:t appName:t? createdAt:d expiresAt:d'),
 ('agent_conversation','conversation','userId:u entityId:u title:t createdAt:d updatedAt:d'),
 ('agent_message','conversation.message','conversationId:u role:t content:t toolCallsJson:t? toolCallId:t? citationsJson:t? touchesTaxOrInvestment:b createdAt:d')
) AS r(k,t,cols);
INSERT INTO inventory(kind,disposition) VALUES
 ('agent_access_token','revoke personal grants and re-authorize scopes'),
 ('agent_oauth_client','review clients and redirect registrations before re-registration'),
 ('agent_oauth_grant','revoke grants and refresh families and require consent'),
 ('agent_oauth_request','cancel or prove expiry of requests and codes'),
 ('agent_provider_settings','retire keys and require explicit provider opt-in'),
 ('entity_invite','reconcile accepted memberships, revoke pending invitations and reissue'),
 ('plaid_connection','reconcile accounts and cursor before disconnect and re-link'),
 ('agent_usage_reservation','resolve each outstanding attempt against usage'),
 ('data_import_blob','finish or archive ordered parts and verify import outcome'),
 ('wallet_network_state','verify network cursors and replay boundaries'),
 ('entitlement','reconcile billing rights and periods by provider'),
 ('stripe_customer','verify customer mapping without creating duplicates'),
 ('asset_price','prove historical coverage and rebuild before retirement'),
 ('solana_billing_challenge','reconcile settled challenges and prove expiry'),
 ('wallet_preview_rate_window','preserve counters or prove window expiry');

-- Inventory every blocker in one snapshot before any application row is
-- copied. Never select a denied payload, hash, token, cursor or ciphertext.
CREATE FUNCTION pg_temp.retention_counts() RETURNS TABLE(kind text,quantity bigint,decision text)
 LANGUAGE plpgsql AS $$
BEGIN
 IF current_database() !~ '^synthetic_cutover_[0-9a-f]{32}$' OR current_user<>'synthetic'
 THEN RAISE EXCEPTION 'use a new synthetic database'; END IF;
 FOR kind,decision IN SELECT i.kind,i.disposition FROM inventory i WHERE i.target IS NULL ORDER BY i.kind LOOP
   EXECUTE format('SELECT count(*) FROM recovery_copy.%I',kind) INTO quantity;
   RETURN NEXT;
 END LOOP;
END $$;

CREATE TEMP VIEW field_spec AS
 SELECT kind,split_part(f,':',1) AS field, right(f,1)='?' AS optional,
 CASE left(split_part(f,':',2),1)
  WHEN 'j' THEN 'json' WHEN 't' THEN 'text' WHEN 'd' THEN 'timestamp without time zone' WHEN 'i' THEN 'bigint'
  WHEN 'b' THEN 'boolean' WHEN 'u' THEN 'uuid' END AS datatype
 FROM inventory CROSS JOIN LATERAL unnest(string_to_array(columns_spec,' ')) AS a(f);

CREATE TEMP TABLE identity_map(legacy uuid PRIMARY KEY, kit uuid UNIQUE NOT NULL);
CREATE TEMP TABLE source_rows(kind text NOT NULL, data jsonb NOT NULL);
CREATE INDEX ON source_rows(kind,(data->>'id'));
CREATE TEMP TABLE source_manifest(kind text PRIMARY KEY, quantity bigint NOT NULL, digest text NOT NULL);
-- retained_objects stands in for an independently restored private object store.
CREATE TEMP TABLE source_files(path text PRIMARY KEY, content bytea NOT NULL);
CREATE TEMP TABLE retained_objects(LIKE source_files INCLUDING ALL);
CREATE TEMP TABLE source_json(kind text,id uuid,field text,raw text NOT NULL,PRIMARY KEY(kind,id,field));
CREATE TEMP VIEW received_manifest AS
 SELECT k.kind, count(r.data) AS quantity,
 encode(sha256(convert_to(coalesce(string_agg(encode(sha256(convert_to(r.data::text,'UTF8')),'hex'),
 '' ORDER BY (r.data->>'id')::uuid),''),'UTF8')),'hex') AS digest
 FROM inventory k LEFT JOIN source_rows r USING (kind) GROUP BY k.kind
 UNION ALL SELECT '@identity',count(*),encode(sha256(convert_to(coalesce(
 string_agg(legacy::text||kit::text,'' ORDER BY legacy),''),'UTF8')),'hex') FROM identity_map
 UNION ALL SELECT '@files',count(*),encode(sha256(convert_to(coalesce(string_agg(
 jsonb_build_array(path,encode(sha256(content),'hex'))::text,'' ORDER BY path COLLATE "C"),''),'UTF8')),'hex') FROM source_files
 UNION ALL SELECT '@json',count(*),encode(sha256(convert_to(coalesce(string_agg(
 jsonb_build_array(kind,id,field,raw)::text,'' ORDER BY kind COLLATE "C",id,field COLLATE "C"),''),'UTF8')),'hex') FROM source_json;

CREATE FUNCTION pg_temp.verify_manifest() RETURNS void LANGUAGE plpgsql AS $$
BEGIN
 IF EXISTS (SELECT FROM pg_temp.source_rows r LEFT JOIN pg_temp.inventory i USING(kind)
            WHERE i.target IS NULL)
 THEN RAISE EXCEPTION 'empty extract or unsupported table'; END IF;
 IF EXISTS (SELECT FROM pg_temp.received_manifest r FULL JOIN pg_temp.source_manifest s USING(kind)
            WHERE (r.quantity,r.digest) IS DISTINCT FROM (s.quantity,s.digest))
 THEN RAISE EXCEPTION 'source inventory, count or digest mismatch'; END IF;
 IF EXISTS (SELECT FROM source_json WHERE raw IS NOT JSON WITH UNIQUE KEYS)
 OR EXISTS (SELECT FROM source_json s FULL JOIN (
    SELECT r.kind,(data->>'id')::uuid id,f.field,data->f.field AS val
    FROM source_rows r JOIN field_spec f USING(kind)
    WHERE f.datatype='json' AND data->>f.field IS NOT NULL) v USING(kind,id,field)
    WHERE s.raw::jsonb IS DISTINCT FROM v.val)
 THEN RAISE EXCEPTION 'invalid or missing JSON original'; END IF;
END $$;

CREATE FUNCTION pg_temp.spellings() RETURNS SETOF source_json LANGUAGE plpgsql AS $$
DECLARE r record;
BEGIN
 FOR r IN SELECT * FROM field_spec WHERE datatype='json' LOOP
   RETURN QUERY EXECUTE format('SELECT $1,id,$2,%I::text FROM recovery_copy.%I WHERE %I IS NOT NULL',
                         r.field,r.kind,r.field) USING r.kind,r.field;
 END LOOP;
END $$;

CREATE FUNCTION pg_temp.check_originals() RETURNS void LANGUAGE plpgsql AS $$
BEGIN
 IF EXISTS ((TABLE retained_objects EXCEPT ALL TABLE source_files) UNION ALL
            (TABLE source_files EXCEPT ALL TABLE retained_objects))
 OR EXISTS ((SELECT * FROM pg_temp.spellings() EXCEPT ALL TABLE source_json) UNION ALL
            (TABLE source_json EXCEPT ALL SELECT * FROM pg_temp.spellings()))
 THEN RAISE EXCEPTION 'restored originals diverged'; END IF;
END $$;

CREATE FUNCTION pg_temp.restore_spelling() RETURNS void LANGUAGE plpgsql AS $$
DECLARE r record;
BEGIN
 FOR r IN SELECT * FROM field_spec WHERE datatype='json' LOOP
   EXECUTE format('UPDATE recovery_copy.%I t SET %I=s.raw::json FROM source_json s
     WHERE s.kind=$1 AND s.field=$2 AND s.id=t.id AND t.%I::jsonb=s.raw::jsonb AND t.%I::text<>s.raw',
     r.kind,r.field,r.field,r.field) USING r.kind,r.field;
 END LOOP;
 PERFORM pg_temp.check_originals();
END $$;

-- Normalize legacy timestamps at the boundary. Keep nested data and explicit
-- nulls intact. The old schema stored UTC without a time zone, to microseconds.
CREATE FUNCTION pg_temp.canonical(k text, v jsonb) RETURNS jsonb LANGUAGE plpgsql STABLE AS $$
DECLARE f record; result jsonb := '{}'::jsonb; x jsonb;
BEGIN
 IF jsonb_typeof(v) IS DISTINCT FROM 'object' OR EXISTS (
    SELECT FROM jsonb_object_keys(v) key WHERE NOT EXISTS
    (SELECT FROM pg_temp.field_spec WHERE kind=k AND field=key))
 THEN RAISE EXCEPTION 'unknown field in %',k; END IF;
 FOR f IN SELECT * FROM pg_temp.field_spec WHERE kind=k LOOP
   x:=v->f.field;
   IF x IS NULL OR x='null'::jsonb THEN
     IF NOT f.optional THEN RAISE EXCEPTION 'missing %.%',k,f.field; END IF;
   ELSIF f.datatype='timestamp without time zone' THEN
     IF jsonb_typeof(x)<>'string' OR x#>>'{}' !~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}(T[0-9]{2}:[0-9]{2}:[0-9]{2}([.][0-9]+)?(Z|[+]00:00)?)?$'
     THEN RAISE EXCEPTION 'invalid UTC %.%',k,f.field; END IF;
     x:=to_jsonb(((x#>>'{}')::timestamp)::text);
     x:=to_jsonb(replace(x#>>'{}',' ','T')||'Z');
   ELSIF f.datatype='uuid' THEN
     IF x IS DISTINCT FROM to_jsonb((x#>>'{}')::uuid) THEN RAISE EXCEPTION 'noncanonical %.%',k,f.field; END IF;
   ELSIF (f.datatype='bigint' AND (jsonb_typeof(x)<>'number' OR x::text !~ '^-?[0-9]+$'
                              OR abs(x::text::numeric)>9007199254740991))
      OR (f.datatype='boolean' AND jsonb_typeof(x)<>'boolean')
      OR (f.datatype='text' AND jsonb_typeof(x)<>'string')
   THEN RAISE EXCEPTION 'invalid %.%',k,f.field; END IF;
   result:=result||jsonb_build_object(f.field,x);
 END LOOP;
 RETURN result;
END $$;
