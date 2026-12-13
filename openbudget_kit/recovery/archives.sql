-- No scanner or provider is involved. Validate again before planning replay.
CREATE FUNCTION pg_temp.verify_archives() RETURNS void LANGUAGE plpgsql AS $$
DECLARE w record; h jsonb; t jsonb; p jsonb; total numeric; account jsonb;
BEGIN
 FOR p IN SELECT payload::jsonb FROM personal_records WHERE kind='usageHistory' LOOP
   IF p->>'provider' NOT IN ('zen','byo','enclave') OR trim(p->>'model')=''
      OR (p->>'costMicroUsd')::bigint<0 OR (p->>'completionTokens')::bigint<0
      OR (p->>'cachedTokens')::bigint NOT BETWEEN 0 AND (p->>'promptTokens')::bigint
      OR (p->>'createdAt')::timestamp>now() AT TIME ZONE 'UTC'
      OR (p->>'provider'='byo' AND ((p->>'costMicroUsd')::bigint<>0
          OR p->>'allowancePeriodStart' IS NOT NULL OR p->>'allowancePeriodEnd' IS NOT NULL))
      OR (p->>'provider'<>'byo' AND (p->>'allowancePeriodStart' IS NULL OR p->>'allowancePeriodEnd' IS NULL
          OR (p->>'allowancePeriodEnd')::timestamptz>now()
          OR (p->>'allowancePeriodStart')::timestamptz>=(p->>'allowancePeriodEnd')::timestamptz
          OR (p->>'createdAt')::timestamptz<(p->>'allowancePeriodStart')::timestamptz))
      OR (p->>'conversationId' IS NOT NULL AND NOT EXISTS(SELECT FROM domain_rows c
          WHERE c.target='conversation' AND c.id=(p->>'conversationId')::uuid AND c.v->>'userId'=p->>'userId'))
   THEN RAISE EXCEPTION 'usage ownership, cost or period needs reconciliation'; END IF;
 END LOOP;

 FOR w IN SELECT e.*,s.data FROM domain_rows e LEFT JOIN source_rows s ON s.kind='wallet'
          AND s.data->>'id'=e.id::text WHERE e.target='wallet' LOOP
   IF w.data IS NULL OR w.data->>'descriptorCiphertext' IS NOT NULL OR w.data->>'descriptorNonce' IS NOT NULL
      OR w.data->>'lastSignature' IS NOT NULL OR w.data->>'scanNetworks' IS NOT NULL
      OR w.data->>'lastSyncError' IS NOT NULL OR w.data->>'address' LIKE 'hd:%' OR trim(w.data->>'address')=''
      OR w.v ?| ARRAY['address','descriptorCiphertext','descriptorNonce','scanNetworks','lastSignature','lastSyncError']
      OR w.v->'archived' IS DISTINCT FROM 'true'::jsonb OR w.v->>'syncStatus' IS DISTINCT FROM 'synced'
      OR w.v->>'lastSyncedAt' IS NULL OR (w.v->>'lastSyncedAt')::timestamptz>now()
      OR w.v->>'network' NOT IN ('solanaMainnet','bitcoinMainnet','xrplMainnet')
   THEN RAISE EXCEPTION 'wallet custody or scanner state needs reconciliation'; END IF;
   SELECT v INTO account FROM domain_rows WHERE target='account' AND book_id=w.book_id
       AND id=(w.v->>'accountId')::uuid;
   IF account IS NULL OR account->>'kind'<>'crypto' OR account->>'currencyCode'<>'USD'
      OR account->>'balanceSource'<>'valuations' OR (account->>'onBudget')::boolean
      OR account->>'reportedBalanceAt' IS NOT NULL OR account->>'reportedBalanceMinor' IS NOT NULL
      OR NOT EXISTS(SELECT FROM domain_rows x WHERE target='valuation' AND book_id=w.book_id
         AND x.v->>'accountId'=account->>'id' AND x.v->>'source'='wallet')
   THEN RAISE EXCEPTION 'wallet requires its own off-budget valuation account'; END IF;
   total:=0;
   FOR h IN SELECT * FROM jsonb_array_elements(w.v->'holdings') LOOP
     IF h->>'walletId' IS DISTINCT FROM w.id::text OR h->>'network' IS DISTINCT FROM w.v->>'network'
        OR trim(h->>'assetId')='' OR h->>'position' NOT IN ('available','staked','unclaimedRewards')
        OR h->>'spamVerdict' NOT IN ('clean','suspected','hiddenByUser','allowedByUser')
        OR h->>'quantityRaw' !~ '^[0-9]{1,128}$' OR (h->>'decimals')::bigint NOT BETWEEN 0 AND 36
        OR h->>'priceQuality' NOT IN ('unpriced','cached','derived','live')
        OR h->>'priceCurrencyCode'<>'USD' OR (h->>'costBasisMinor')::bigint<0
        OR (coalesce(h->>'costBasisMinor',h->>'realizedPnlMinor') IS NOT NULL AND
            (h->>'pnlAsOf' IS NULL OR h->>'priceCurrencyCode' IS DISTINCT FROM 'USD'))
        OR (h->>'priceQuality'='unpriced' AND (h->>'unitPrice' IS NOT NULL OR h->>'valueMinor' IS NOT NULL))
        OR (h->>'priceQuality'<>'unpriced' AND (h->>'priceCurrencyCode' IS DISTINCT FROM 'USD'
            OR h->>'unitPrice' IS NULL OR length(h->>'unitPrice')>128 OR h->>'unitPrice' !~ '^[0-9]+([.][0-9]+)?$'
            OR (h->>'unitPrice')::numeric<=0 OR h->>'priceAsOf' IS NULL
            OR (h->>'priceAsOf')::timestamptz>now() OR h->>'priceSource' IS NULL
            OR h->>'priceSource' NOT IN ('helius','jupiter','magicEden','derived','coingecko','defillama')
            OR (h->>'valueMinor')::numeric IS DISTINCT FROM round((h->>'quantityRaw')::numeric
                 *(h->>'unitPrice')::numeric*('1e'||(2-(h->>'decimals')::int)::text)::numeric)))
     THEN RAISE EXCEPTION 'wallet holding quantity or mark mismatch'; END IF;
     IF h->>'spamVerdict' IN ('clean','allowedByUser') THEN
       total:=total+coalesce((h->>'valueMinor')::numeric,0);
     END IF;
   END LOOP;
   IF total<>(account->>'balanceMinor')::numeric THEN RAISE EXCEPTION 'wallet balance mismatch'; END IF;
   FOR t IN SELECT * FROM jsonb_array_elements(w.v->'transactions') LOOP
     IF t->>'walletId' IS DISTINCT FROM w.id::text OR t->>'network' IS DISTINCT FROM w.v->>'network'
        OR t ? 'rawJson' OR trim(t->>'signature')='' OR (t->>'slot')::bigint<0
        OR (t->>'tags' IS NOT NULL AND (jsonb_typeof(t->'tags')<>'array'
           OR EXISTS(SELECT FROM jsonb_array_elements(t->'tags') tag WHERE jsonb_typeof(tag)<>'string')))
        OR (coalesce(t->>'costBasisMinor',t->>'proceedsMinor',t->>'realizedPnlMinor') IS NOT NULL
            AND NOT EXISTS(SELECT FROM minor_units WHERE code=t->>'pnlCurrencyCode'))
        OR (t->>'costBasisMinor')::numeric<0 OR (t->>'proceedsMinor')::numeric<0
        OR (t->>'realizedPnlMinor')::numeric<>(t->>'proceedsMinor')::numeric-(t->>'costBasisMinor')::numeric
     THEN RAISE EXCEPTION 'wallet transaction or estimates mismatch'; END IF;
   END LOOP;
 END LOOP;
END $$;
