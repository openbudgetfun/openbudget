-- Reviewed logical boundary at 707c4b5. Every public application table must be
-- accounted for, including empty ones. Never select values from denied tables.
-- u=UUID, t=text, b=boolean, i=bigint, d=UTC timestamp without zone. ?=nullable.
CREATE TEMP TABLE inventory (
 kind text PRIMARY KEY, target text UNIQUE, columns_spec text, disposition text NOT NULL
);
INSERT INTO inventory(kind,target,columns_spec,disposition) SELECT k,t,'id:u '||cols,'convert'
FROM (VALUES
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
INSERT INTO inventory(kind,disposition)
SELECT unnest(string_to_array(names,' ')),reason FROM (VALUES
 ('agent_access_token agent_oauth_client agent_oauth_grant agent_oauth_request agent_provider_settings entity_invite plaid_connection solana_billing_challenge','revoke and re-enrol separately'),
 ('audit_event agent_proposal agent_usage_record agent_usage_reservation','audit, retention or pending decisions'),
 ('data_import data_import_blob data_import_link document_link receipt_attachment','file integrity, retention or deduplication'),
 ('contact invoice invoice_delivery invoice_line invoice_payment invoice_profile notice tax_profile','business and statutory records'),
 ('account_valuation asset_price fx_rate institution institution_location wallet wallet_holding wallet_network_state wallet_preview_rate_window wallet_transaction','valuation, market or institution records'),
 ('entitlement imagined_scenario stripe_customer transaction_rule user_settings','unported application state')
) AS r(names,reason);

CREATE TEMP VIEW field_spec AS
 SELECT kind,split_part(f,':',1) AS field, right(f,1)='?' AS optional,
 CASE left(split_part(f,':',2),1)
  WHEN 't' THEN 'text' WHEN 'd' THEN 'timestamp without time zone' WHEN 'i' THEN 'bigint'
  WHEN 'b' THEN 'boolean' WHEN 'u' THEN 'uuid' END AS datatype
 FROM inventory CROSS JOIN LATERAL unnest(string_to_array(columns_spec,' ')) AS a(f);

CREATE TEMP TABLE identity_map(legacy uuid PRIMARY KEY, kit uuid UNIQUE NOT NULL);
CREATE TEMP TABLE source_rows(kind text NOT NULL, data jsonb NOT NULL);
CREATE INDEX ON source_rows(kind,(data->>'id'));
CREATE TEMP TABLE source_manifest(kind text PRIMARY KEY, quantity bigint NOT NULL, digest text NOT NULL);
CREATE TEMP VIEW received_manifest AS
 SELECT k.kind, count(r.data) AS quantity,
 encode(sha256(convert_to(coalesce(string_agg(encode(sha256(convert_to(r.data::text,'UTF8')),'hex'),
 '' ORDER BY (r.data->>'id')::uuid),''),'UTF8')),'hex') AS digest
 FROM inventory k LEFT JOIN source_rows r USING (kind) GROUP BY k.kind
 UNION ALL SELECT '@identity',count(*),encode(sha256(convert_to(coalesce(
 string_agg(legacy::text||kit::text,'' ORDER BY legacy),''),'UTF8')),'hex') FROM identity_map;

CREATE FUNCTION pg_temp.verify_manifest() RETURNS void LANGUAGE plpgsql AS $$
BEGIN
 IF EXISTS (SELECT FROM pg_temp.source_rows r LEFT JOIN pg_temp.inventory i USING(kind)
            WHERE i.target IS NULL)
 THEN RAISE EXCEPTION 'empty extract or unsupported table'; END IF;
 IF EXISTS (SELECT FROM pg_temp.received_manifest r FULL JOIN pg_temp.source_manifest s USING(kind)
            WHERE (r.quantity,r.digest) IS DISTINCT FROM (s.quantity,s.digest))
 THEN RAISE EXCEPTION 'source inventory, count or digest mismatch'; END IF;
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
