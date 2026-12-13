-- Assertions for the narrow synthetic fixture only. No billing or sync writes.
DO $$
BEGIN
 IF current_user <> 'synthetic' OR current_database() !~ '^synthetic_history_[a-f0-9]{32}$'
 THEN RAISE EXCEPTION 'isolated fixture required'; END IF;
 IF EXISTS(SELECT FROM wallet_network_state) OR EXISTS(SELECT FROM agent_usage_reservation)
    OR EXISTS(SELECT FROM entitlement) OR EXISTS(SELECT FROM stripe_customer)
    OR EXISTS(SELECT FROM plaid_connection) OR EXISTS(SELECT FROM solana_billing_challenge)
    OR EXISTS(SELECT FROM wallet_preview_rate_window)
 THEN RAISE EXCEPTION 'operator reconciliation required'; END IF;
 IF EXISTS(SELECT FROM src_agent_conversation c LEFT JOIN src_entity e ON c."entityId"=e.id
    WHERE c."userId" IS DISTINCT FROM e."ownerId")
 THEN RAISE EXCEPTION 'conversation ownership mismatch'; END IF;
 IF EXISTS(SELECT FROM src_wallet w LEFT JOIN src_account a ON a.id=w."accountId"
    WHERE w.address<>'synthetic-invalid-address' OR w."descriptorCiphertext" IS NOT NULL
    OR w."descriptorNonce" IS NOT NULL OR w."scanNetworks" IS NOT NULL OR w."lastSignature" IS NOT NULL
    OR w."syncStatus"<>'synced' OR w."lastSyncedAt" IS NULL OR w."lastSyncError" IS NOT NULL
    OR a."entityId" IS DISTINCT FROM w."entityId" OR a.kind<>'crypto'
    OR a."currencyCode"<>'USD' OR a."balanceSource"<>'valuations' OR a."onBudget"
    OR a."plaidConnectionId" IS NOT NULL OR a."plaidAccountId" IS NOT NULL
    OR a."balanceMinor" IS DISTINCT FROM (SELECT v."valueMinor" FROM src_account_valuation v
       WHERE v."accountId"=a.id AND v.source='wallet' ORDER BY v."valuationDate" DESC LIMIT 1))
 THEN RAISE EXCEPTION 'unsupported link or wallet state'; END IF;
 IF EXISTS(SELECT FROM src_wallet_holding h LEFT JOIN src_wallet w ON w.id=h."walletId"
    WHERE w.network IS DISTINCT FROM h.network OR h."quantityRaw" !~ '^[0-9]{1,128}$'
    OR h.decimals NOT BETWEEN 0 AND 36 OR h.position NOT IN ('available','staked','unclaimedRewards')
    OR h."spamVerdict" NOT IN ('clean','allowedByUser','suspected','hiddenByUser')
    OR h."priceQuality" NOT IN ('cached','unpriced')
    OR (h."priceQuality"='unpriced' AND (h."valueMinor" IS NOT NULL OR h."unitPrice" IS NOT NULL))
    OR (h."priceQuality"='cached' AND (h."unitPrice" IS NULL OR h."unitPrice" !~ '^[0-9]+([.][0-9]+)?$'
       OR h."priceCurrencyCode" IS DISTINCT FROM 'USD' OR h."priceAsOf" IS NULL OR h."unitPrice"::numeric<=0
       OR h."valueMinor" IS DISTINCT FROM round(h."quantityRaw"::numeric*h."unitPrice"::numeric
          *('1e'||(2-h.decimals)::text)::numeric))))
 THEN RAISE EXCEPTION 'invalid holding or mark'; END IF;
 IF EXISTS(SELECT FROM src_wallet w JOIN src_account a ON a.id=w."accountId"
    WHERE a."balanceMinor" IS DISTINCT FROM (SELECT coalesce(sum(h."valueMinor"),0) FROM src_wallet_holding h
        WHERE h."walletId"=w.id AND h."spamVerdict" IN ('clean','allowedByUser')))
 THEN RAISE EXCEPTION 'wallet balance mismatch'; END IF;
 IF EXISTS(SELECT FROM src_wallet_transaction t LEFT JOIN src_wallet w ON w.id=t."walletId"
    WHERE w.network IS DISTINCT FROM t.network OR (t."realizedPnlMinor" IS NOT NULL AND
        (t."pnlCurrencyCode" IS DISTINCT FROM 'USD' OR
         t."realizedPnlMinor" IS DISTINCT FROM t."proceedsMinor"::numeric-t."costBasisMinor"::numeric)))
 THEN RAISE EXCEPTION 'transaction estimates mismatch'; END IF;
 -- The native reader sums recent costs by created_at, including closed periods.
 IF EXISTS(SELECT FROM src_agent_usage_record u LEFT JOIN src_agent_conversation c ON c.id=u."conversationId"
    WHERE (u."conversationId" IS NOT NULL AND c."userId" IS DISTINCT FROM u."userId")
    OR u.provider NOT IN ('zen','byo','enclave') OR u."costMicroUsd"<0 OR u."completionTokens"<0
    OR u."cachedTokens" NOT BETWEEN 0 AND u."promptTokens" OR u."createdAt">=now()-interval '30 days'
    OR (u.provider='byo' AND (u."costMicroUsd"<>0 OR u."allowancePeriodStart" IS NOT NULL OR u."allowancePeriodEnd" IS NOT NULL))
    OR (u.provider<>'byo' AND (u."allowancePeriodStart" IS NULL OR u."allowancePeriodEnd" IS NULL
      OR u."allowancePeriodStart">u."createdAt" OR u."createdAt">=u."allowancePeriodEnd" OR u."allowancePeriodEnd">now())))
 THEN RAISE EXCEPTION 'usage ownership or period mismatch'; END IF;
END $$;

-- Supported ledger subset is owner-posted GBP history with identity or
-- manually priced yen. Provider quotes are retained separately as evidence.
DO $$
BEGIN
 IF EXISTS(SELECT FROM src_ledger_account a LEFT JOIN src_entity e ON a."entityId"=e.id
   WHERE e."accountingMode" IS DISTINCT FROM 'ledger' OR e."baseCurrencyCode"<>'GBP'
    OR a."type" NOT IN ('asset','liability','equity','income','expense')
    OR a."currencyCode" IS NULL OR a."currencyCode" NOT IN ('GBP','JPY') OR a."systemRole" IS NOT NULL)
 THEN RAISE EXCEPTION 'unsupported ledger account'; END IF;
 IF EXISTS(SELECT FROM src_ledger_period_lock l LEFT JOIN src_entity e ON e.id=l."entityId"
   WHERE l."setBy" IS DISTINCT FROM e."ownerId" OR e."accountingMode"<>'ledger'
    OR l."lockDate"::time<>'00:00')
 THEN RAISE EXCEPTION 'invalid lock owner or date'; END IF;
 IF EXISTS(SELECT FROM src_journal j LEFT JOIN src_entity e ON j."entityId"=e.id
   WHERE e.id IS NULL OR j."postedBy" IS DISTINCT FROM e."ownerId" OR j."postedAt" IS NULL
    OR j.date::time<>'00:00' OR j.status NOT IN ('posted','reversed')
    OR j."sourceTransactionId" IS NOT NULL OR j."sourceRevision" IS NOT NULL
    OR j.source NOT IN ('manual','reversal') OR (j.source='reversal')<>(j."reversalOfJournalId" IS NOT NULL)
    OR (j.source='reversal' AND j.status<>'posted'))
 THEN RAISE EXCEPTION 'unsupported journal provenance'; END IF;
 IF EXISTS(SELECT FROM src_audit_event a LEFT JOIN src_entity e ON e.id=a."entityId"
    LEFT JOIN src_journal j ON j.id=a."subjectId" AND j."entityId"=e.id
    WHERE j.id IS NULL OR a."actorId" IS DISTINCT FROM e."ownerId"
    OR a.action<>'journalPosted' OR a."subjectType" IS DISTINCT FROM 'journal'
    OR a."payloadJson"::jsonb IS DISTINCT FROM jsonb_build_object('reference',j.reference))
 THEN RAISE EXCEPTION 'invalid audit ownership or subject'; END IF;
 IF EXISTS(SELECT FROM src_fx_rate r WHERE r.provider<>'currencyapi'
    OR r."currencyCode" NOT IN ('USD','GBP','JPY') OR r."rateDate"::time<>'00:00'
    OR r."rateDate">r."fetchedAt" OR r.rate !~ '^[0-9]{1,24}([.][0-9]{1,24})?$'
    OR r.rate::numeric<=0 OR (r."currencyCode"='USD' AND r.rate::numeric<>1))
 THEN RAISE EXCEPTION 'unsupported quote'; END IF;
 IF EXISTS(SELECT FROM src_journal_line l LEFT JOIN src_journal j ON j.id=l."journalId"
    LEFT JOIN src_ledger_account a ON a.id=l."ledgerAccountId" AND a."entityId"=j."entityId"
    WHERE a.id IS NULL OR a."currencyCode"<>l."currencyCode"
    OR least(l."debitMinor",l."creditMinor",l."baseDebitMinor",l."baseCreditMinor")<0
    OR greatest(l."debitMinor",l."creditMinor",l."baseDebitMinor",l."baseCreditMinor")>9007199254740991
    OR (l."debitMinor">0)=(l."creditMinor">0) OR (l."baseDebitMinor">0)<>(l."debitMinor">0)
    OR (l."baseCreditMinor">0)<>(l."creditMinor">0))
 THEN RAISE EXCEPTION 'invalid journal line or account ownership'; END IF;
 IF EXISTS(SELECT FROM src_journal_line l JOIN src_journal j ON j.id=l."journalId"
    WHERE l."fxRateDate"::time<>'00:00' OR l."fxRateDate">j.date
    OR l."fxRate" !~ '^[0-9]{1,24}([.][0-9]{1,24})?$' OR l."fxRate"::numeric<=0
    OR (l."currencyCode"='GBP' AND (l."fxRateSource"<>'identity' OR l."fxRate"::numeric<>1))
    OR (l."currencyCode"='JPY' AND l."fxRateSource"<>'manual')
    OR l."baseDebitMinor"::numeric+l."baseCreditMinor" IS DISTINCT FROM
       round((l."debitMinor"::numeric+l."creditMinor")*l."fxRate"::numeric*
        CASE l."currencyCode" WHEN 'JPY' THEN 100 ELSE 1 END))
 THEN RAISE EXCEPTION 'inconsistent historical FX amount'; END IF;
 IF EXISTS(SELECT FROM src_journal j LEFT JOIN src_journal_line l ON l."journalId"=j.id
    GROUP BY j.id HAVING count(l.id)<2 OR min(l."lineNumber")<>0 OR max(l."lineNumber")<>count(*)-1
      OR count(DISTINCT l."lineNumber")<>count(*) OR sum(l."baseDebitMinor")<>sum(l."baseCreditMinor")
      OR sum(l."baseDebitMinor")>9007199254740991)
 THEN RAISE EXCEPTION 'unbalanced or incomplete journal'; END IF;
 IF EXISTS(SELECT FROM src_journal j WHERE
    (SELECT count(*) FROM src_journal r WHERE r."reversalOfJournalId"=j.id)
    <> CASE WHEN j.status='reversed' THEN 1 ELSE 0 END)
    OR EXISTS(SELECT FROM src_journal r LEFT JOIN src_journal j ON j.id=r."reversalOfJournalId"
      WHERE r.source='reversal' AND (j.id IS NULL OR j."entityId"<>r."entityId" OR j.date>r.date
      OR (SELECT count(*) FROM src_journal_line WHERE "journalId"=j.id)<>
         (SELECT count(*) FROM src_journal_line WHERE "journalId"=r.id)))
    OR EXISTS(SELECT FROM src_journal r JOIN src_journal_line undo ON undo."journalId"=r.id
      JOIN src_journal_line original ON original."journalId"=r."reversalOfJournalId"
      AND original."lineNumber"=undo."lineNumber"
      WHERE (to_jsonb(undo)-'id'-'journalId') IS DISTINCT FROM
       ((to_jsonb(original)-'id'-'journalId') || jsonb_build_object(
       'debitMinor',original."creditMinor",'creditMinor',original."debitMinor",
       'baseDebitMinor',original."baseCreditMinor",'baseCreditMinor',original."baseDebitMinor")))
 THEN RAISE EXCEPTION 'invalid reversal link or amounts'; END IF;
END $$;
