-- Validate both the first projection and the frozen Kit snapshot. ID existence
-- alone is insufficient. Every reference must belong to the same book.
CREATE TEMP VIEW receipt_paths AS
 SELECT *,coalesce(v->>'storagePath','receipts/'||book_id||'/'||id) AS path
 FROM domain_rows WHERE target='receipt';

CREATE FUNCTION pg_temp.verify_history() RETURNS void LANGUAGE plpgsql AS $$
BEGIN
 IF EXISTS (SELECT FROM domain_rows a WHERE a.target='account' AND a.v->>'balanceSource'='valuations'
    AND ((a.v->>'balanceMinor')::bigint IS DISTINCT FROM coalesce((
         SELECT (e.v->>'valueMinor')::bigint FROM domain_rows e WHERE e.target='valuation' AND e.v->>'accountId'=a.id::text
         ORDER BY (e.v->>'valuationDate')::date DESC LIMIT 1),0)
       OR EXISTS (SELECT FROM domain_rows t WHERE t.target IN ('transaction','recurringTransaction') AND t.v->>'accountId'=a.id::text)))
 OR EXISTS (SELECT FROM domain_rows e JOIN books b ON b.id=e.book_id WHERE target='valuation' AND (
    v->>'source' NOT IN ('manual','imported','wallet') OR
    (v->>'source'='wallet') IS DISTINCT FROM EXISTS(SELECT FROM domain_rows w WHERE w.target='wallet'
        AND w.book_id=e.book_id AND w.v->>'accountId'=e.v->>'accountId') OR (v->>'valuationDate')::timestamp::time<>'00:00'
    OR (v->>'valuationDate')::date NOT BETWEEN date '1900-01-01' AND (now() AT TIME ZONE (b.details::jsonb->>'timeZone'))::date
    OR NOT EXISTS (SELECT FROM domain_rows a WHERE a.target='account' AND a.id=(e.v->>'accountId')::uuid
        AND a.book_id=e.book_id AND a.v->>'balanceSource'='valuations')))
 THEN RAISE EXCEPTION 'valuation source or latest balance mismatch'; END IF;
 IF EXISTS (SELECT FROM domain_rows e CROSS JOIN LATERAL (VALUES
   ('contact',e.v->>'contactId'),('journal',e.v->>'journalId'),
   ('transaction',e.v->>'transactionId'),('receipt',e.v->>'documentId'),
   ('import',e.v->>'dataImportId'),('conversation',e.v->>'conversationId')) f(kind,ref)
   WHERE ref IS NOT NULL AND NOT EXISTS(SELECT FROM domain_rows p
     WHERE p.target=f.kind AND p.id=ref::uuid AND p.book_id=e.book_id))
 THEN RAISE EXCEPTION 'missing or cross-book history parent'; END IF;

 IF EXISTS (SELECT FROM domain_rows WHERE target='invoiceProfile' AND
   (v->>'logoPath' IS NOT NULL OR v->>'logoToken' IS NOT NULL OR v->>'logoMimeType' IS NOT NULL
    OR (v->>'remindersEnabled')::boolean OR (v->>'numberWidth')::int NOT BETWEEN 1 AND 18
    OR (v->>'nextNumber')::bigint<1 OR v->>'taxRounding' NOT IN ('perLine','perInvoice')))
 OR EXISTS (SELECT FROM domain_rows WHERE target='invoice' AND
   (v->>'publicToken' IS NOT NULL OR v->>'pdfPath' IS NOT NULL OR v->>'pdfSha256' IS NOT NULL
    OR (v->>'remindersEnabled')::boolean OR v->>'status' NOT IN ('draft','issued','voided')
    OR v->>'taxRounding' NOT IN ('perLine','perInvoice') OR v->>'source' NOT IN ('created','imported')
    OR (v->>'dueDate')::date < (v->>'issueDate')::date OR v->>'currencyCode' !~ '^[A-Z]{3}$'
    OR (v->>'status'='issued' AND v->>'number' IS NULL)
    OR (v->>'status'='voided')<>(v->>'voidedAt' IS NOT NULL)
    OR (v->>'status'<>'issued' AND (v->>'paidMinor')::bigint<>0)
    OR v->>'taxCurrencyRate' IS NOT NULL OR v->>'taxCurrencyRateDate' IS NOT NULL
    OR v->>'taxInTaxCurrencyMinor' IS NOT NULL))
 THEN RAISE EXCEPTION 'invoice needs issuance, FX, file or delivery policy'; END IF;
 IF EXISTS (SELECT FROM domain_rows i WHERE target='invoice' AND (
    (v->>'totalMinor')::bigint<>(v->>'subtotalMinor')::bigint+(v->>'taxMinor')::bigint
    OR (v->>'paidMinor')::bigint NOT BETWEEN 0 AND (v->>'totalMinor')::bigint
    OR (v->>'paidMinor')::bigint<>(SELECT coalesce(sum((p->>'amountMinor')::bigint),0) FROM jsonb_array_elements(v->'payments') p)
    OR ((v->>'subtotalMinor')::bigint,(v->>'taxMinor')::bigint) IS DISTINCT FROM
       (SELECT ROW(sum((l->>'netMinor')::bigint)::bigint,sum((l->>'taxMinor')::bigint)::bigint) FROM jsonb_array_elements(v->'lines') l)
    OR EXISTS(SELECT FROM jsonb_array_elements(v->'lines') l GROUP BY l->>'position' HAVING count(*)>1)
    OR EXISTS(SELECT FROM jsonb_array_elements(v->'lines') l WHERE l->>'taxKind' NOT IN
        ('standard','zeroRated','exempt','reverseCharge','noTax')
        OR (l->>'grossMinor')::bigint<>(l->>'netMinor')::bigint+(l->>'taxMinor')::bigint)
    OR EXISTS(SELECT FROM jsonb_array_elements(v->'deliveries') d WHERE d->>'invoiceId' IS DISTINCT FROM id::text
        OR d->>'kind' NOT IN ('invoice','reminder','markedSent') OR d->>'pdfSha256' IS NOT NULL)
    OR EXISTS(SELECT FROM jsonb_array_elements(v->'payments') p WHERE p->>'invoiceId' IS DISTINCT FROM id::text
        OR (p->>'amountMinor')::bigint<=0 OR (p->>'transactionId' IS NOT NULL AND NOT EXISTS(
          SELECT FROM domain_rows t JOIN domain_rows a ON a.target='account' AND a.book_id=t.book_id AND a.id=(t.v->>'accountId')::uuid
          WHERE t.target='transaction' AND t.book_id=i.book_id AND t.id=(p->>'transactionId')::uuid
          AND a.v->>'currencyCode'=i.v->>'currencyCode' AND (t.v->>'amountMinor')::bigint=(p->>'amountMinor')::bigint)))))
 THEN RAISE EXCEPTION 'invoice totals, child or payment mismatch'; END IF;

 IF EXISTS (SELECT FROM domain_rows a WHERE target='audit' AND (
    NOT EXISTS (SELECT FROM books b WHERE b.id=a.book_id AND (b.owner_id=(a.v->>'actorId')::uuid
      OR EXISTS(SELECT FROM memberships m WHERE m.book_id=b.id AND m.account_id=(a.v->>'actorId')::uuid
        AND m.role IN ('admin','editor','accountant'))))
    OR (v->>'payloadJson') IS NOT JSON OBJECT WITH UNIQUE KEYS
    OR NOT EXISTS(SELECT FROM domain_rows p WHERE p.book_id=a.book_id AND p.id=(a.v->>'subjectId')::uuid
      AND (a.v->>'action',a.v->>'subjectType',p.target) IN (
       ('ledgerEnabled','entity','book'),('ledgerAccountCreated','ledgerAccount','chart'),
       ('ledgerAccountArchived','ledgerAccount','chart'),('journalPosted','journal','journal'),
       ('journalReversed','journal','journal'),('lockSet','periodLock','lock'),
       ('transactionEdited','transaction','transaction'),('transactionDeleted','transaction','transaction'),
       ('balanceRepaired','account','account')))))
 THEN RAISE EXCEPTION 'unsupported or cross-book audit subject'; END IF;

 IF EXISTS (SELECT FROM domain_rows WHERE target='import' AND (
    v->>'status' NOT IN ('applied','discarded') OR (v->>'status'='applied')<>(v->>'appliedAt' IS NOT NULL)
    OR jsonb_typeof(v->'fileNames')<>'array' OR jsonb_typeof(v->'summary') NOT IN ('object','null')
    OR jsonb_typeof(v->'progress') NOT IN ('object','null')
    OR v->>'source' NOT IN ('ynabApi','ynabExport','monarch','copilot','mint','rocketMoney','lunchMoney','goodbudget','xero','otherCsv')))
 OR EXISTS (SELECT FROM domain_rows l WHERE target='importLink' AND (
    NOT EXISTS(SELECT FROM domain_rows s WHERE s.target='import' AND s.id=(l.v->>'dataImportId')::uuid AND s.v->>'status'='applied')
    OR v->>'kind' NOT IN ('account','category','envelope','goal','transaction','allocation','transfer')
    OR (v->>'targetId' IS NOT NULL AND NOT EXISTS(SELECT FROM domain_rows t
      WHERE t.book_id=l.book_id AND t.id=(l.v->>'targetId')::uuid
      AND t.target=CASE l.v->>'kind' WHEN 'goal' THEN 'envelopeGoal' WHEN 'transfer' THEN 'transaction' ELSE l.v->>'kind' END
      AND (l.v->>'kind'<>'transfer' OR t.v->>'transferId' IS NOT NULL)
      AND (l.v->>'kind'<>'transaction' OR t.v->>'externalId'='import:'||left(encode(sha256(convert_to(
        (l.v->>'scope')||'|'||(l.v->>'sourceId'),'UTF8')),'hex'),40))))))
 THEN RAISE EXCEPTION 'unresolved import or invalid provenance'; END IF;

 IF EXISTS (SELECT FROM domain_rows p CROSS JOIN LATERAL (SELECT (v->>'payloadJson')::jsonb AS args) j
    WHERE target='proposal' AND (v->>'status' NOT IN ('applied','dismissed') OR v->>'resolvedAt' IS NULL
      OR v->>'kind'<>'moveMoney' OR (v->>'payloadJson') IS NOT JSON OBJECT WITH UNIQUE KEYS
      OR (args-ARRAY['fromEnvelopeId','toEnvelopeId','amountMinor','month'])<>'{}'
      OR coalesce((args->>'amountMinor')::bigint,0)<=0 OR coalesce((args->>'month')::int,0)%100 NOT BETWEEN 1 AND 12
      OR (SELECT count(*) FROM domain_rows e WHERE e.target='envelope' AND e.book_id=p.book_id
          AND e.id::text IN (args->>'fromEnvelopeId',args->>'toEnvelopeId'))<>2
      OR (v->>'conversationId' IS NOT NULL AND NOT EXISTS(SELECT FROM domain_rows c
           WHERE c.target='conversation' AND c.id=(p.v->>'conversationId')::uuid AND c.v->>'userId'=p.v->>'userId'))))
 THEN RAISE EXCEPTION 'unresolved or invalid private proposal'; END IF;

 IF EXISTS (SELECT FROM domain_rows e JOIN books b ON b.id=e.book_id WHERE
    (target='taxProfile' AND ((v->>'profileJson') IS NOT JSON OBJECT WITH UNIQUE KEYS
     OR (v->>'profileJson')::jsonb->>'jurisdiction' IS DISTINCT FROM b.details::jsonb->>'countryCode'
     OR (v->>'profileJson')::jsonb->>'entityKind' IS DISTINCT FROM b.details::jsonb->>'kind'
     OR ((v->>'profileJson')::jsonb->>'accountingPeriodEndMonth')::int IS DISTINCT FROM (b.details::jsonb->>'fiscalYearEndMonth')::int
     OR ((v->>'profileJson')::jsonb->>'accountingPeriodEndDay')::int IS DISTINCT FROM (b.details::jsonb->>'fiscalYearEndDay')::int))
    OR (target='scenario' AND ((v->>'requestJson') IS NOT JSON OBJECT WITH UNIQUE KEYS
        OR v->>'currencyCode'<>b.details::jsonb->>'baseCurrencyCode'))
    OR (target='notice' AND (v->>'kind' NOT IN ('councilPcn','privateParkingCharge','speedingNotice','fixedPenalty','courtFine','latePaymentFee','overdraftCharge')
       OR v->>'status' NOT IN ('open','challenged','paid','cancelled','closed') OR (v->>'remindByEmail')::boolean
       OR jsonb_typeof(v->'stages')<>'array' OR jsonb_typeof(v->'deadlines')<>'array'
       OR jsonb_typeof(v->'steps') NOT IN ('null','array') OR (v->>'fullAmountMinor')::bigint<0
       OR (v->>'status'='paid')<>(v->>'paidMinor' IS NOT NULL) OR (v->>'paidMinor')::bigint<0
       OR (v->>'status'='paid')<>(v->>'paidOn' IS NOT NULL))))
 THEN RAISE EXCEPTION 'unsupported profile, scenario or notice'; END IF;

 IF EXISTS (SELECT FROM receipt_paths r FULL JOIN source_files s USING(path)
    FULL JOIN book_files f ON f.id=r.id AND f.book_id=r.book_id
    WHERE r.id IS NULL OR s.path IS NULL OR f.id IS NULL OR s.content<>f.content OR f.digest IS DISTINCT FROM r.v->>'digest'
    OR octet_length(s.content)<>(r.v->>'sizeBytes')::bigint OR r.v->>'expiresAt' IS NOT NULL
    OR (r.v->>'inboxUpload')::boolean<>(r.v->>'inboxKeptAt' IS NOT NULL)
    OR (r.v->>'inboxUpload')::boolean<>(r.v->>'journalId' IS NULL)
    OR (r.v->>'journalId' IS NOT NULL AND NOT EXISTS(SELECT FROM books b WHERE b.id=r.book_id AND b.details::jsonb->>'accountingMode'='ledger'))
    OR r.path !~ ('^receipts/'||r.book_id||'/'||r.id||'([.](jpg|jpeg|png|webp))?$')
    OR NOT CASE r.v->>'mimeType'
      WHEN 'application/pdf' THEN substring(s.content,1,5)=convert_to('%PDF-','UTF8')
      WHEN 'image/jpeg' THEN substring(s.content,1,3)=decode('ffd8ff','hex')
      WHEN 'image/png' THEN substring(s.content,1,8)=decode('89504e470d0a1a0a','hex')
      WHEN 'image/webp' THEN substring(s.content,1,4)=convert_to('RIFF','UTF8') AND substring(s.content,9,4)=convert_to('WEBP','UTF8')
      ELSE false END)
 OR EXISTS (SELECT FROM receipt_paths WHERE v->>'journalId' IS NOT NULL GROUP BY v->>'journalId' HAVING count(*)>25)
 THEN RAISE EXCEPTION 'unmatched, temporary or invalid original'; END IF;
 IF EXISTS (SELECT FROM domain_rows l WHERE target='documentLink' AND (
     (v->>'transactionId' IS NULL)=(v->>'accountId' IS NULL) OR NOT EXISTS(SELECT FROM receipt_paths r
       WHERE r.id=(l.v->>'documentId')::uuid AND r.book_id=l.book_id AND (r.v->>'inboxUpload')::boolean)))
 OR EXISTS(SELECT FROM domain_rows WHERE target='documentLink' GROUP BY v->>'documentId'
    HAVING count(*)>25 OR count(*)<>count(DISTINCT (v->>'transactionId',v->>'accountId')))
 THEN RAISE EXCEPTION 'invalid or ambiguous document link'; END IF;
END $$;
