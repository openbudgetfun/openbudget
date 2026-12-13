-- Invert the application projection. The sealed sidecar holds invitation
-- metadata, the exact answer string and original transfer timestamps. It must
-- be available even when the initial migration appears successful.
CREATE TEMP VIEW domain_rows AS
 SELECT 'book' AS target,id, id AS book_id, details::jsonb AS v FROM books
 UNION ALL SELECT kind,id,book_id,payload::jsonb FROM entries;

CREATE TEMP VIEW reconstructed AS
 SELECT 'fx_rate' AS kind,payload::jsonb AS data FROM daily_rates
 UNION ALL SELECT 'institution',payload::jsonb FROM institutions
 UNION ALL SELECT 'institution_location',payload::jsonb FROM institution_locations
 UNION ALL SELECT 'entity' AS kind, b.details::jsonb||jsonb_build_object('ownerId',i.legacy) AS data
 FROM books b LEFT JOIN identity_map i ON i.kit=b.owner_id
 UNION ALL
 SELECT CASE WHEN p.kind='usageHistory' THEN 'agent_usage_record' ELSE 'user_settings' END,p.payload::jsonb||jsonb_build_object('userId',i.legacy)
 FROM personal_records p JOIN identity_map i ON i.kit=p.account_id WHERE p.kind IN ('settings','usageHistory')
 UNION ALL
 SELECT 'entity_member',coalesce(r.data,'{}')||jsonb_build_object(
   'id',m.id,'entityId',m.book_id,'userId',i.legacy,'role',m.role)
 FROM memberships m LEFT JOIN identity_map i ON i.kit=m.account_id
 LEFT JOIN source_rows r ON r.kind='entity_member' AND r.data->>'id'=m.id::text
 UNION ALL
 SELECT k.kind, CASE e.target
   WHEN 'account' THEN e.v-'__className__'
   WHEN 'payee' THEN e.v-'__className__'
   WHEN 'transaction' THEN (e.v-'lines'-'transferId') -
       (CASE WHEN e.v->>'importKey' IS NULL THEN 'importKey' ELSE '' END)
   WHEN 'journal' THEN (e.v-'lines'-'baseTotalMinor')||jsonb_build_object('postedBy',i.legacy)
   WHEN 'template' THEN e.v-'lines'
   WHEN 'wallet' THEN (e.v-ARRAY['archived','holdings','transactions'])||jsonb_build_object(
      'address',r.data->'address','descriptorCiphertext',NULL,'descriptorNonce',NULL,
      'lastSignature',NULL,'scanNetworks',NULL,'lastSyncError',NULL)
   WHEN 'valuation' THEN e.v-'entityId'
   WHEN 'invoice' THEN e.v-ARRAY['lines','payments','deliveries']
   WHEN 'audit' THEN e.v||jsonb_build_object('actorId',i.legacy)
   WHEN 'import' THEN e.v||jsonb_build_object('userId',i.legacy)
   WHEN 'proposal' THEN e.v||jsonb_build_object('userId',i.legacy)
   WHEN 'lock' THEN (e.v-'createdAt'-'updatedAt')||jsonb_build_object('setBy',i.legacy)
   WHEN 'conversation' THEN (e.v-'messages')||jsonb_build_object('userId',i.legacy)
   WHEN 'project' THEN (e.v-'createdAt')||jsonb_build_object('userId',i.legacy)
   WHEN 'view' THEN e.v||jsonb_build_object('userId',i.legacy)
   WHEN 'preference' THEN e.v-'yes'
   WHEN 'lifeGoal' THEN (e.v-'answers')||jsonb_build_object('answersJson',
       CASE WHEN (r.data->>'answersJson')::jsonb=e.v->'answers' THEN r.data->>'answersJson'
            ELSE (e.v->'answers')::text END)
   ELSE e.v END
 FROM domain_rows e JOIN inventory k ON k.target=e.target AND k.target<>'book'
 LEFT JOIN identity_map i ON i.kit=coalesce(e.v->>'userId',e.v->>'setBy',e.v->>'postedBy',e.v->>'actorId')::uuid
 LEFT JOIN source_rows r ON r.kind=k.kind AND r.data->>'id'=e.id::text
 UNION ALL
 SELECT 'wallet_holding',part FROM domain_rows e CROSS JOIN LATERAL jsonb_array_elements(e.v->'holdings') part
 WHERE e.target='wallet'
 UNION ALL
 SELECT 'wallet_transaction',part||jsonb_build_object('rawJson',r.data->'rawJson')
 FROM domain_rows e CROSS JOIN LATERAL jsonb_array_elements(e.v->'transactions') part
 LEFT JOIN source_rows r ON r.kind='wallet_transaction' AND r.data->>'id'=part->>'id'
 WHERE e.target='wallet'
 UNION ALL
 SELECT nested.kind,part
 FROM domain_rows e JOIN (VALUES ('journal','journal_line','lines'),('template','budget_template_line','lines'),
   ('invoice','invoice_line','lines'),('invoice','invoice_delivery','deliveries'),('invoice','invoice_payment','payments'),
   ('transaction','transaction_line','lines'),('conversation','agent_message','messages')) nested(target,kind,field)
 ON e.target=nested.target CROSS JOIN LATERAL jsonb_array_elements(e.v->nested.field) part
 UNION ALL
 SELECT 'transfer',jsonb_build_object('id',a.v->>'transferId','fromTransactionId',a.id,'toTransactionId',b.id,
         'createdAt',r.data->'createdAt')
 FROM domain_rows a JOIN domain_rows b ON a.v->>'transferId'=b.v->>'transferId'
 AND a.target='transaction' AND b.target='transaction' AND a.book_id=b.book_id
 AND (a.v->>'amountMinor')::bigint<0 AND (b.v->>'amountMinor')::bigint>0
 LEFT JOIN source_rows r ON r.kind='transfer' AND r.data->>'id'=a.v->>'transferId';

CREATE FUNCTION pg_temp.check_target() RETURNS void LANGUAGE plpgsql AS $$
BEGIN
 IF EXISTS (SELECT FROM personal_records p WHERE p.kind NOT IN ('settings','usageHistory')
      OR p.payload::jsonb->>'id' IS DISTINCT FROM p.id::text
      OR p.payload::jsonb->>'userId' IS DISTINCT FROM p.account_id::text
      OR (p.kind='settings' AND coalesce(p.payload::jsonb->>'reportingCurrencyCode','') NOT IN ('GBP','EUR','USD'))
      OR NOT EXISTS(SELECT FROM identity_map i WHERE i.kit=p.account_id))
 OR EXISTS (SELECT FROM entries e LEFT JOIN inventory i ON i.target=e.kind
            WHERE i.target IS NULL OR i.target IN ('book','membership','settings','usageHistory') OR i.target LIKE '%.%')
 THEN RAISE EXCEPTION 'unmapped Kit records'; END IF;
 IF EXISTS (SELECT FROM domain_rows e LEFT JOIN books b ON b.id=e.book_id
      WHERE b.id IS NULL OR e.v->>'id' IS DISTINCT FROM e.id::text
      OR (e.target='book' AND e.v->>'ownerId' IS DISTINCT FROM b.owner_id::text)
      OR (e.target<>'book' AND e.v->>'entityId' IS DISTINCT FROM e.book_id::text))
 OR EXISTS (SELECT FROM memberships m LEFT JOIN books b ON b.id=m.book_id WHERE b.id IS NULL)
 THEN RAISE EXCEPTION 'target row identity mismatch'; END IF;
 IF EXISTS (SELECT FROM domain_rows e CROSS JOIN LATERAL jsonb_array_elements(
    CASE WHEN target='conversation' THEN v->'messages' ELSE v->'lines' END) part
    WHERE part->>(CASE target WHEN 'invoice' THEN 'invoiceId' WHEN 'transaction' THEN 'transactionId' WHEN 'template' THEN 'templateId'
                      WHEN 'journal' THEN 'journalId' WHEN 'conversation' THEN 'conversationId' END)
          IS DISTINCT FROM e.id::text)
 THEN RAISE EXCEPTION 'target child attached to wrong parent'; END IF;
 IF EXISTS (SELECT FROM domain_rows e WHERE
   (target='preference' AND v->'yes' IS DISTINCT FROM to_jsonb((v->>'importance')::int>=3))
   OR (target='journal' AND v->'baseTotalMinor' IS DISTINCT FROM
       (SELECT to_jsonb(sum((l->>'baseDebitMinor')::bigint)) FROM jsonb_array_elements(v->'lines') l))
   OR (target='account' AND v->>'__className__' IS DISTINCT FROM 'Account')
   OR (target='payee' AND v->>'__className__' IS DISTINCT FROM 'Payee'))
 THEN RAISE EXCEPTION 'inconsistent derived fields'; END IF;
 IF EXISTS (SELECT FROM domain_rows WHERE target='transaction' AND v->>'transferId' IS NOT NULL
    GROUP BY v->>'transferId' HAVING count(*)<>2 OR count(DISTINCT book_id)<>1
     OR count(DISTINCT v->>'accountId')<>2 OR sum((v->>'baseAmountMinor')::bigint)<>0
     OR min((v->>'amountMinor')::bigint)>=0 OR max((v->>'amountMinor')::bigint)<=0)
 THEN RAISE EXCEPTION 'invalid transfer pair'; END IF;
 PERFORM pg_temp.verify_history();
 PERFORM pg_temp.verify_financial();
 PERFORM pg_temp.verify_archives();
END $$;
