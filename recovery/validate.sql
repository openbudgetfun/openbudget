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

-- Synthetic register, private history and object subset. Check relationships
-- which are independent foreign keys (or opaque UUIDs) in the native schema.
DO $$
BEGIN
 IF EXISTS(SELECT FROM src_entity_member m LEFT JOIN src_entity e ON e.id=m."entityId"
    WHERE m.role<>'viewer' OR m."invitedById" IS DISTINCT FROM e."ownerId"
       OR m."userId"=e."ownerId" OR NOT EXISTS(SELECT FROM owners WHERE old_id=m."userId"))
    OR EXISTS(SELECT FROM src_entity WHERE "linkedPersonalEntityId" IS NOT NULL)
 THEN RAISE EXCEPTION 'membership needs review'; END IF;
 IF EXISTS(SELECT FROM src_envelope a LEFT JOIN src_category b ON b.id=a."categoryId"
    WHERE a."entityId" IS DISTINCT FROM b."entityId" OR a."defaultLedgerAccountId" IS NOT NULL)
    OR EXISTS(SELECT FROM (
       SELECT "entityId","envelopeId" FROM src_envelope_goal UNION ALL
       SELECT "entityId","envelopeId" FROM src_life_goal UNION ALL
       SELECT "entityId","envelopeId" FROM src_monthly_allocation UNION ALL
       SELECT "entityId","envelopeId" FROM src_transaction_rule UNION ALL
       SELECT "entityId","envelopeId" FROM src_recurring_transaction UNION ALL
       SELECT t."entityId",l."envelopeId" FROM src_budget_template_line l
          LEFT JOIN src_budget_template t ON t.id=l."templateId"
    ) i LEFT JOIN src_envelope e ON e.id=i."envelopeId" WHERE i."entityId" IS DISTINCT FROM e."entityId")
    OR EXISTS(SELECT FROM src_monthly_allocation WHERE month%100 NOT BETWEEN 1 AND 12)
 THEN RAISE EXCEPTION 'invalid envelope relationship'; END IF;
 IF EXISTS(SELECT FROM src_recurring_transaction r JOIN src_account a ON a.id=r."accountId"
       WHERE a."entityId"<>r."entityId" OR r."isActive")
    OR EXISTS(SELECT FROM (SELECT "entityId","payeeId" FROM src_transaction_rule UNION ALL
               SELECT "entityId","payeeId" FROM src_recurring_transaction) r
               LEFT JOIN src_payee p ON p.id=r."payeeId" WHERE p."entityId" IS DISTINCT FROM r."entityId")
 THEN RAISE EXCEPTION 'unreviewed schedule or payee'; END IF;
 IF EXISTS(SELECT FROM src_asset_price p WHERE p."expiresAt">=now() OR p."fetchedAt">=p."expiresAt"
       OR p."unitPrice" !~ '^[0-9]{1,24}([.][0-9]{1,24})?$' OR p."unitPrice"::numeric<=0
       OR NOT EXISTS(SELECT FROM src_wallet_holding h WHERE h.network=p.network AND h."assetId"=p."assetId"
         AND h."priceCurrencyCode"=p."currencyCode" AND h."unitPrice"=p."unitPrice"
         AND h."priceSource"=p.source AND h."priceAsOf"=p."fetchedAt"))
 THEN RAISE EXCEPTION 'unreconciled or active asset price'; END IF;
 IF EXISTS(SELECT FROM src_institution WHERE "plaidInstitutionId" IS NOT NULL)
    OR EXISTS(SELECT FROM src_account a WHERE a."plaidConnectionId" IS NOT NULL OR a."plaidAccountId" IS NOT NULL
        OR a."reportedBalanceMinor" IS NOT NULL OR a."reportedBalanceAt" IS NOT NULL
        OR a."balanceSource" NOT IN ('transactions','valuations')
        OR (a."institutionId" IS NOT NULL AND NOT EXISTS(SELECT FROM src_institution i WHERE i.id=a."institutionId"))
        OR (a."ledgerAccountId" IS NOT NULL AND NOT EXISTS(SELECT FROM src_ledger_account l
            WHERE l.id=a."ledgerAccountId" AND l."entityId"=a."entityId" AND l."currencyCode"=a."currencyCode"))
        OR a."balanceMinor" IS DISTINCT FROM CASE WHEN a."balanceSource"='transactions'
           THEN (SELECT sum(t."amountMinor") FROM src_transaction t WHERE t."accountId"=a.id)
           ELSE (SELECT v."valueMinor" FROM src_account_valuation v WHERE v."accountId"=a.id
                 ORDER BY v."valuationDate" DESC,v.id DESC LIMIT 1) END)
 THEN RAISE EXCEPTION 'provider link or account balance mismatch'; END IF;
 IF EXISTS(SELECT FROM src_transfer f
    LEFT JOIN src_transaction a ON a.id=f."fromTransactionId"
    LEFT JOIN src_transaction b ON b.id=f."toTransactionId"
    WHERE a.id IS NULL OR b.id IS NULL OR a."entityId"<>b."entityId" OR a."accountId"=b."accountId"
       OR a.date<>b.date OR a."amountMinor">=0 OR b."amountMinor"<=0
       OR a."baseAmountMinor"::numeric+b."baseAmountMinor"<>0)
    OR EXISTS(SELECT FROM (SELECT "fromTransactionId" id FROM src_transfer UNION ALL
                          SELECT "toTransactionId" FROM src_transfer) f GROUP BY id HAVING count(*)<>1)
 THEN RAISE EXCEPTION 'transfer pair mismatch'; END IF;
 IF EXISTS(SELECT FROM src_transaction t LEFT JOIN src_account a ON a.id=t."accountId"
    LEFT JOIN src_entity e ON e.id=t."entityId"
    LEFT JOIN LATERAL (SELECT rate::numeric price,"rateDate" AS quote_day FROM src_fx_rate
            WHERE "currencyCode"='JPY' AND "rateDate"<=t.date ORDER BY "rateDate" DESC LIMIT 1) yen ON true
    LEFT JOIN LATERAL (SELECT rate::numeric price,"rateDate" AS quote_day FROM src_fx_rate
            WHERE "currencyCode"='GBP' AND "rateDate"<=t.date ORDER BY "rateDate" DESC LIMIT 1) gbp ON true
    WHERE a."entityId" IS DISTINCT FROM t."entityId" OR a."balanceSource"<>'transactions'
       OR e."baseCurrencyCode" IS DISTINCT FROM 'GBP' OR t.date::time<>'00:00' OR t."fxRateDate">t.date
       OR t."externalId" IS NOT NULL OR t."recurringTransactionId" IS NOT NULL OR t."payeeId" IS NOT NULL
       OR t."fxRate" !~ '^[0-9]{1,16}([.][0-9]{1,12})?$' OR t."fxRate"::numeric<=0
       OR t."baseAmountMinor"<>round(t."amountMinor"::numeric*t."fxRate"::numeric*
                               CASE a."currencyCode" WHEN 'JPY' THEN 100 ELSE 1 END)
       OR NOT (CASE a."currencyCode"
           WHEN 'GBP' THEN t."fxRateSource"='identity' AND t."fxRate"::numeric=1 AND t."fxRateDate"=t.date
           WHEN 'JPY' THEN CASE t."fxRateSource"
             WHEN 'market' THEN yen.price IS NOT NULL AND gbp.price IS NOT NULL
               AND gbp.price=yen.price*t."fxRate"::numeric AND t."fxRateDate"=least(yen.quote_day,gbp.quote_day)
             WHEN 'implied' THEN t."fxRateDate"=t.date AND EXISTS(
               SELECT FROM src_transfer f WHERE f."fromTransactionId"=t.id)
               AND t."baseAmountMinor"=t."amountMinor"::numeric*100*t."fxRate"::numeric
             ELSE false END
           ELSE false END))
 THEN RAISE EXCEPTION 'register FX or ownership mismatch'; END IF;
 IF EXISTS(SELECT FROM src_transaction t LEFT JOIN src_transaction_line l ON t.id=l."transactionId"
    GROUP BY t.id HAVING count(l.id)=0 OR min(l."sortOrder")<>0 OR max(l."sortOrder")<>count(l.id)-1
       OR count(DISTINCT l."sortOrder")<>count(l.id) OR sum(l."amountMinor")<>t."amountMinor"
       OR sum(l."baseAmountMinor")<>t."baseAmountMinor")
    OR EXISTS(SELECT FROM src_transaction_line l JOIN src_transaction t ON t.id=l."transactionId"
       JOIN src_account a ON a.id=t."accountId" WHERE l."ledgerAccountId" IS NOT NULL OR l."envelopeId" IS NOT NULL
       OR abs(l."baseAmountMinor"::numeric-round(l."amountMinor"::numeric*t."fxRate"::numeric*
             CASE a."currencyCode" WHEN 'JPY' THEN 100 ELSE 1 END))>
          CASE WHEN a."currencyCode"='JPY' AND l."sortOrder"=0 THEN 1 ELSE 0 END)
 THEN RAISE EXCEPTION 'register split mismatch'; END IF;
END $$;

DO $$
BEGIN
 IF EXISTS(SELECT FROM src_invoice i LEFT JOIN src_contact c ON i."contactId"=c.id
    WHERE c."entityId" IS DISTINCT FROM i."entityId" OR i."publicToken" IS NOT NULL
       OR i."pdfPath" IS NOT NULL OR i."pdfSha256" IS NOT NULL OR i."remindersEnabled"
       OR i.status<>'issued' OR i."currencyCode"<>'GBP' OR i."taxInclusive" OR i."taxRounding"<>'perLine'
       OR i."subtotalMinor" IS DISTINCT FROM (SELECT sum("netMinor") FROM src_invoice_line WHERE "invoiceId"=i.id)
       OR i."taxMinor" IS DISTINCT FROM (SELECT sum("taxMinor") FROM src_invoice_line WHERE "invoiceId"=i.id)
       OR i."totalMinor"<>i."subtotalMinor"::numeric+i."taxMinor"
       OR i."paidMinor" IS DISTINCT FROM (SELECT sum("amountMinor") FROM src_invoice_payment WHERE "invoiceId"=i.id))
    OR EXISTS(SELECT FROM src_invoice_line WHERE "discountBasisPoints"<>0 OR "taxKind"<>'standard'
       OR "netMinor"<>round("unitPriceMinor"::numeric*"quantityThousandths"/1000)
       OR "taxMinor"<>round("netMinor"::numeric*"taxRateBasisPoints"/10000)
       OR "grossMinor"<>"netMinor"::numeric+"taxMinor")
    OR EXISTS(SELECT FROM src_invoice_payment WHERE "transactionId" IS NOT NULL OR "amountMinor"<=0)
    OR EXISTS(SELECT FROM src_invoice_delivery WHERE kind<>'markedSent' OR NOT succeeded OR "toEmail" IS NOT NULL)
    OR EXISTS(SELECT FROM src_invoice_profile WHERE "logoToken" IS NOT NULL OR "logoPath" IS NOT NULL OR "remindersEnabled")
 THEN RAISE EXCEPTION 'invoice history mismatch or external action'; END IF;
 IF EXISTS(SELECT FROM src_data_import i LEFT JOIN src_entity e ON i."entityId"=e.id
       WHERE i."userId" IS DISTINCT FROM e."ownerId" OR i.status<>'applied' OR i."appliedAt" IS NULL)
    OR EXISTS(SELECT FROM src_data_import_link l LEFT JOIN src_data_import i ON i.id=l."dataImportId"
       LEFT JOIN src_account a ON a.id=l."targetId" WHERE l.kind<>'account' OR l.scope<>i.source
       OR l."entityId" IS DISTINCT FROM i."entityId" OR l."entityId" IS DISTINCT FROM a."entityId")
 THEN RAISE EXCEPTION 'import target mismatch'; END IF;
 IF EXISTS(SELECT FROM src_receipt_attachment r FULL JOIN source_objects s ON r."storagePath"=s.path
       WHERE r.id IS NULL OR s.path IS NULL OR r."expiresAt" IS NOT NULL
       OR s.path<>'receipts/'||r."entityId"||'/'||r.id OR r."mimeType"<>'text/plain'
       OR r."sizeBytes"<>octet_length(s.content) OR r.digest IS DISTINCT FROM encode(sha256(s.content),'hex')
       OR (r."journalId" IS NOT NULL AND NOT EXISTS(SELECT FROM src_journal j WHERE j.id=r."journalId"
           AND j."entityId"=r."entityId")))
 THEN RAISE EXCEPTION 'receipt object mismatch'; END IF;
 IF EXISTS(SELECT FROM src_document_link l LEFT JOIN src_receipt_attachment d ON d.id=l."documentId"
       LEFT JOIN src_transaction t ON t.id=l."transactionId" WHERE l."entityId" IS DISTINCT FROM d."entityId"
       OR l."entityId" IS DISTINCT FROM t."entityId" OR l."accountId" IS NOT NULL)
 THEN RAISE EXCEPTION 'document link mismatch'; END IF;
 IF EXISTS(SELECT FROM (SELECT "userId","entityId" FROM src_project_draft UNION ALL
           SELECT "userId","entityId" FROM src_agent_view UNION ALL
           SELECT "userId","entityId" FROM src_agent_proposal) p LEFT JOIN src_entity e ON e.id=p."entityId"
           WHERE p."userId" IS DISTINCT FROM e."ownerId")
    OR EXISTS(SELECT FROM src_agent_proposal p LEFT JOIN src_agent_conversation c ON c.id=p."conversationId"
       WHERE p."userId" IS DISTINCT FROM c."userId" OR p."entityId" IS DISTINCT FROM c."entityId"
       OR p.status<>'dismissed' OR p."resolvedAt" IS NULL OR p.kind<>'moveMoney'
       OR NOT EXISTS(SELECT FROM src_envelope e WHERE e."entityId"=p."entityId"
                      AND e.id::text=p."payloadJson"::jsonb->>'fromEnvelopeId')
       OR NOT EXISTS(SELECT FROM src_envelope e WHERE e."entityId"=p."entityId"
                      AND e.id::text=p."payloadJson"::jsonb->>'toEnvelopeId'))
    OR EXISTS(SELECT FROM src_agent_view WHERE "expiresAt">now())
    OR EXISTS(SELECT FROM src_notice WHERE "remindByEmail" OR status<>'paid' OR "paidMinor" IS DISTINCT FROM "fullAmountMinor")
 THEN RAISE EXCEPTION 'private history ownership or active state'; END IF;
END $$;
